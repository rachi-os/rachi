//! The fixtures: fake Claude Code, fake API, recorder, and a service wired to them.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use agentctl_core::crypto::Key;
use agentctl_core::keys::{KeySource, PlainFileKey};
use agentctl_core::paths::Paths;
use agentctl_core::store::AccountId;
use agentctl_core::time::{Clock, Moment, SystemClock};
use rachi_agent::AgentError;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::claude_code::ClaudeCode;
use crate::claude_code::profile::{FetchError, ProfileRequest};
use crate::claude_code::renew::Renewer;
use crate::claude_code::service::{Ask, Notifier, PlanRunner, Seams, Service, Urgency};
use crate::claude_code::sessions::{Launcher, Process, Processes, Step, Terminal, Window, Windows};
use crate::claude_code::usage::UsageRequest;

pub const SESSION_ID: &str = "11111111-2222-3333-4444-555555555555";
pub const OWN_PID: u32 = 4242;

pub fn login(name: &str, suffix: &str, expires: i64) -> Value {
    json!({
        "claudeAiOauth": {
            "accessToken": format!("sk-ant-oat-{name}-{suffix}"),
            "refreshToken": format!("sk-ant-ort-{name}-{suffix}"),
            "expiresAt": expires,
            "scopes": ["user:inference"],
            "subscriptionType": "pro",
            "rateLimitTier": "default_claude_ai",
        },
        "oauthAccount": {
            "accountUuid": format!("uuid-{name}"),
            "emailAddress": format!("{name}@example.com"),
            "organizationName": format!("{name} org"),
            "displayName": name,
            "organizationType": "claude_pro",
            "billingType": "stripe",
            "subscriptionCreatedAt": "2026-02-03T08:00:00Z",
            "claudeCodeTrialEndsAt": null,
            "hasExtraUsageEnabled": false,
        },
    })
}

pub const FAR: i64 = 9_999_999_999_999;

/// Plays `claude auth login`: rewrites the live login files like Claude Code does.
pub struct FakeClaude {
    pub dir: PathBuf,
    pub credentials: PathBuf,
    pub claude_json: PathBuf,
}

impl FakeClaude {
    fn new(home: &Path) -> Self {
        let dir = home.join(".claude");
        fs::create_dir_all(&dir).unwrap();
        let claude = Self {
            credentials: dir.join(".credentials.json"),
            claude_json: home.join(".claude.json"),
            dir,
        };
        fs::write(
            &claude.credentials,
            json!({"mcpOAuth": {"srv": {"token": "mcp-secret"}}}).to_string(),
        )
        .unwrap();
        fs::write(
            &claude.claude_json,
            json!({"projects": {"/x": {"a": 1}}, "theme": "dark"}).to_string(),
        )
        .unwrap();
        claude
    }

    pub fn sign_in(&self, name: &str, suffix: &str, expires: i64) {
        let data = login(name, suffix, expires);
        let mut creds = read_json(&self.credentials);
        creds["claudeAiOauth"] = data["claudeAiOauth"].clone();
        fs::write(&self.credentials, creds.to_string()).unwrap();
        let mut config = read_json(&self.claude_json);
        config["oauthAccount"] = data["oauthAccount"].clone();
        fs::write(&self.claude_json, config.to_string()).unwrap();
    }

    pub fn live_token(&self) -> String {
        read_json(&self.credentials)["claudeAiOauth"]["accessToken"]
            .as_str()
            .unwrap()
            .to_string()
    }
}

pub fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Both OAuth endpoints agentctl reads: usage limits and the account profile, by the
/// account name inside the fake token.
#[derive(Clone, Default)]
pub struct FakeApi {
    pub usage: Arc<Mutex<HashMap<String, (f64, f64)>>>,
    pub plans: Arc<Mutex<HashMap<String, Value>>>,
}

fn token_name(headers: &[(String, String)]) -> String {
    let (_, bearer) = headers
        .iter()
        .find(|(name, _)| name == "Authorization")
        .unwrap();
    bearer
        .trim_start_matches("Bearer ")
        .split('-')
        .nth(3)
        .unwrap()
        .to_string()
}

fn soon(hours: i64) -> String {
    Moment::from_millis(Moment::now().millis() + hours * 3_600_000).to_string()
}

impl FakeApi {
    pub fn set_usage(&self, name: &str, session: f64, weekly: f64) {
        self.usage
            .lock()
            .unwrap()
            .insert(name.to_string(), (session, weekly));
    }

    pub fn set_all(&self, session: f64, weekly: f64) {
        for name in ["alice", "bob"] {
            self.set_usage(name, session, weekly);
        }
    }

    fn usage_fn(&self) -> impl Fn(&UsageRequest) -> Result<Value, FetchError> + Send + use<> {
        let usage = self.usage.clone();
        move |request| {
            let name = token_name(&request.headers);
            let (session, weekly) = usage
                .lock()
                .unwrap()
                .get(&name)
                .copied()
                .unwrap_or((10.0, 10.0));
            Ok(json!({
                "five_hour": {"utilization": session, "resets_at": soon(2)},
                "seven_day": {"utilization": weekly, "resets_at": soon(90)},
            }))
        }
    }

    fn profile_fn(&self) -> impl Fn(&ProfileRequest) -> Result<Value, FetchError> + Send + use<> {
        let plans = self.plans.clone();
        move |request| {
            let name = token_name(&request.headers);
            let mut org = json!({
                "name": format!("{name} org"),
                "organization_type": "claude_max",
                "rate_limit_tier": "default_claude_max_5x",
                "billing_type": "stripe",
                "subscription_created_at": "2026-01-15T10:00:00Z",
                "has_extra_usage_enabled": false,
            });
            if let Some(extra) = plans.lock().unwrap().get(&name) {
                for (key, value) in extra.as_object().unwrap() {
                    org[key] = value.clone();
                }
            }
            Ok(json!({
                "account": {"has_claude_max": true, "email": format!("{name}@example.com")},
                "organization": org,
            }))
        }
    }
}

/// Collects notifications and the plans that would have run.
#[derive(Clone, Default)]
pub struct Recorder {
    pub sent: Arc<Mutex<Vec<(String, String)>>>,
    pub asked: Arc<Mutex<Vec<Ask>>>,
    pub runs: Arc<Mutex<Vec<Vec<String>>>>,
}

impl Notifier for Recorder {
    fn send(&self, title: &str, body: &str, _urgency: Urgency) {
        self.sent
            .lock()
            .unwrap()
            .push((title.to_string(), body.to_string()));
    }

    fn ask(&self, ask: Ask) {
        self.asked.lock().unwrap().push(ask);
    }
}

impl PlanRunner for Recorder {
    fn run(&self, steps: &[Step]) -> Result<(), AgentError> {
        self.runs
            .lock()
            .unwrap()
            .push(steps.iter().map(Step::describe).collect());
        Ok(())
    }
}

impl Recorder {
    pub fn runs(&self) -> Vec<Vec<String>> {
        self.runs.lock().unwrap().clone()
    }

    pub fn asked_titles(&self) -> Vec<String> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .map(|ask| ask.title.clone())
            .collect()
    }

    pub fn sent(&self) -> Vec<(String, String)> {
        self.sent.lock().unwrap().clone()
    }
}

/// A clock a test moves by hand.
#[derive(Clone)]
pub struct ManualClock(Arc<AtomicI64>);

impl ManualClock {
    pub fn now() -> Self {
        Self::at(Moment::now())
    }

    pub fn at(moment: Moment) -> Self {
        Self(Arc::new(AtomicI64::new(moment.millis())))
    }

    pub fn advance(&self, millis: i64) {
        self.0.fetch_add(millis, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Moment {
        Moment::from_millis(self.0.load(Ordering::SeqCst))
    }
}

struct AliveProcesses(HashSet<u32>);

impl Processes for AliveProcesses {
    fn alive(&self, pid: u32) -> bool {
        self.0.contains(&pid)
    }
    fn list(&self) -> Vec<Process> {
        Vec::new()
    }
    fn parent(&self, _pid: u32) -> u32 {
        0
    }
}

struct NoWindows;

impl Windows for NoWindows {
    fn windows(&self) -> Vec<Window> {
        Vec::new()
    }
}

/// A renewer nobody expects to be called.
pub fn unexpected_renewer() -> Box<dyn Renewer> {
    Box::new(|_: &Path| "the renewer was not expected".to_string())
}

pub struct Rig {
    pub root: TempDir,
    pub paths: Paths,
    pub claude: FakeClaude,
    pub api: FakeApi,
    pub rec: Recorder,
    pub key: Key,
    pub service: Service,
}

pub fn id(name: &str) -> AccountId {
    AccountId::new("claude-code", name).unwrap()
}

impl Rig {
    /// A store with two saved accounts, alice then bob (bob is active), unlocked.
    pub fn new() -> Rig {
        Rig::with_renewer(unexpected_renewer())
    }

    pub fn with_renewer(renewer: Box<dyn Renewer>) -> Rig {
        Rig::with_clock(renewer, Box::new(SystemClock))
    }

    pub fn with_clock(renewer: Box<dyn Renewer>, clock: Box<dyn Clock>) -> Rig {
        let root = TempDir::new().unwrap();
        let env = HashMap::from([(
            "AGENTCTL_HOME".to_string(),
            root.path().join("agentctl").to_string_lossy().into_owned(),
        )]);
        let home = root.path().join("home");
        let paths = Paths::from_env(&env, &home).unwrap();
        let claude = FakeClaude::new(&home);
        let key = Key::from_bytes(&[7; 32]).unwrap();
        agentctl_core::store::Store::new(&paths.data_dir)
            .initialize(&key)
            .unwrap();
        let (api, rec) = (FakeApi::default(), Recorder::default());
        let mut rig = Rig {
            service: build_service(&paths, &home, &api, &rec, renewer, clock),
            root,
            paths,
            claude,
            api,
            rec,
            key,
        };
        let plain = PlainFileKey::from_env(
            &HashMap::from([("AGENTCTL_INSECURE_PLAIN_KEY".to_string(), "1".to_string())]),
            &rig.paths.data_dir,
        )
        .unwrap();
        plain.store(&rig.key).unwrap();
        rig.service.unlock_from(&plain).unwrap();
        rig.claude.sign_in("alice", "1", FAR);
        rig.service.add("alice", false).unwrap();
        rig.claude.sign_in("bob", "1", FAR);
        rig.service.add("bob", false).unwrap();
        rig
    }

    /// A second service over the same files and seams, as after a daemon restart.
    pub fn restarted(&self) -> Service {
        let home = self.root.path().join("home");
        build_service(
            &self.paths,
            &home,
            &self.api,
            &self.rec,
            unexpected_renewer(),
            Box::new(SystemClock),
        )
    }

    /// Writes `policy.toml` from `key = value` lines.
    pub fn policy(&self, text: &str) {
        fs::create_dir_all(&self.paths.config_dir).unwrap();
        fs::write(self.paths.config_dir.join("policy.toml"), text).unwrap();
    }

    pub fn status_file(&self) -> Value {
        read_json(&self.paths.runtime_dir.join("status.json"))
    }

    pub fn account(&self, name: &str) -> crate::claude_code::service::AccountStatus {
        self.service
            .status()
            .unwrap()
            .accounts
            .into_iter()
            .find(|account| account.name == name)
            .unwrap()
    }

    pub fn meta_of(&self, name: &str) -> serde_json::Map<String, Value> {
        self.service.store().meta().unwrap()["accounts"]["claude-code"][name]
            .as_object()
            .cloned()
            .unwrap_or_default()
    }

    pub fn history_kinds(&self, kind: &str) -> usize {
        self.service.store().state().unwrap()["history"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["kind"] == kind)
            .count()
    }

    pub fn write_session(&self, kind: &str, entries: &[Value]) -> String {
        write_session(&self.claude.dir, kind, entries)
    }
}

fn build_service(
    paths: &Paths,
    home: &Path,
    api: &FakeApi,
    rec: &Recorder,
    renewer: Box<dyn Renewer>,
    clock: Box<dyn Clock>,
) -> Service {
    Service::new(
        paths.clone(),
        ClaudeCode::from_env(&HashMap::new(), home),
        Seams {
            usage: Box::new(api.usage_fn()),
            profile: Box::new(api.profile_fn()),
            runner: Box::new(rec.clone()),
            notifier: Box::new(rec.clone()),
            renewer,
            clock,
            processes: Box::new(AliveProcesses(HashSet::from([OWN_PID]))),
            windows: Box::new(NoWindows),
            launcher: Launcher {
                claude: "claude".to_string(),
                terminal: Terminal::Foot,
            },
        },
    )
}

pub fn limit_entry() -> Value {
    json!({
        "type": "assistant",
        "uuid": "e1",
        "timestamp": "2099-01-01T00:00:00.000Z",
        "isApiErrorMessage": true,
        "error": "rate_limit",
        "message": {
            "model": "<synthetic>",
            "content": [{"type": "text", "text": "You've hit your session limit · resets 2am (Asia/Bangkok)"}],
        },
    })
}

/// A "Login expired" stop that happens now, after the account became active.
pub fn login_stop_now() -> Value {
    json!({
        "type": "assistant",
        "uuid": "l1",
        "timestamp": Moment::now().to_string(),
        "isApiErrorMessage": true,
        "error": "authentication_failed",
        "message": {
            "model": "<synthetic>",
            "content": [{"type": "text", "text": "Login expired · Please run /login"}],
        },
    })
}

pub fn ago_minutes(minutes: i64) -> String {
    Moment::from_millis(Moment::now().millis() - minutes * 60_000).to_string()
}

/// One session file and its transcript: a prompt, `entries`, a trailing summary.
pub fn write_session(claude_dir: &Path, kind: &str, entries: &[Value]) -> String {
    let sessions = claude_dir.join("sessions");
    fs::create_dir_all(&sessions).unwrap();
    let info = json!({
        "pid": OWN_PID, "sessionId": SESSION_ID, "cwd": "/home/u/proj", "kind": kind,
        "jobId": "11111111", "status": "idle", "name": "demo", "updatedAt": 1,
    });
    fs::write(sessions.join("1.json"), info.to_string()).unwrap();
    let project = claude_dir.join("projects").join("-home-u-proj");
    fs::create_dir_all(&project).unwrap();
    let mut lines = vec![json!({"type": "user", "uuid": "u0", "message": {"content": "hi"}})];
    lines.extend_from_slice(entries);
    lines.push(json!({"type": "summary", "summary": "x"}));
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    fs::write(project.join(format!("{SESSION_ID}.jsonl")), text).unwrap();
    SESSION_ID.to_string()
}

/// The command line of the continuation the default policy sends.
pub fn resume_line(session_id: &str) -> String {
    let message = agentctl_core::policy::Policy::default().continue_message;
    assert!(
        message.bytes().all(|byte| byte.is_ascii_alphanumeric()),
        "the default message is one plain word, printed without quotes"
    );
    format!("claude --bg --resume {session_id} {message}")
}
