//! What the service reports: accounts with their limits and subscription, the wait, the
//! conversations kept running. Serializable, and never holds a token: only facts the
//! meta keeps in plain.

use std::fs;
use std::os::unix::fs::DirBuilderExt;

use agentctl_core::fsutil::write_atomic_with_mode;
use agentctl_core::policy::{Policy, exhausted};
use agentctl_core::time::Moment;
use agentctl_core::usage::{self, Limit, limits_from_json};
use rachi_agent::AgentError;
use serde::Serialize;
use serde_json::{Map, Value};

use super::meta::{flag, number, text};
use super::sessions::session_brief;
use super::waiting::Waiting;
use super::{PROBE_MIN_INTERVAL_MS, Service};
use crate::claude_code::profile::{EndKind, Period, Snapshot, ends};

/// How many conversations `status.json` lists for the bar panel, which reads only that file.
const STATUS_SESSIONS: usize = 8;
const STATUS_HISTORY: usize = 50;
/// A reading older than this is marked stale (15 minutes).
const STALE_AFTER_MS: i64 = 3 * PROBE_MIN_INTERVAL_MS * 5;

/// The billing periods a renewal can be computed under, by their words.
pub(super) const PERIOD_WORDS: [(&str, Period); 3] = [
    ("monthly", Period::Monthly),
    ("yearly", Period::Yearly),
    ("off", Period::Off),
];

pub(super) fn parse_period(word: &str) -> Option<Period> {
    PERIOD_WORDS
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, period)| *period)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub version: u64,
    pub initialized: bool,
    pub locked: bool,
    pub active: Option<String>,
    pub unknown_login: Option<String>,
    pub accounts: Vec<AccountStatus>,
    /// The policy as `policy.toml` keys.
    pub config: Value,
    pub waiting: Option<Waiting>,
    pub resume_queue: Vec<QueueEntry>,
    pub history: Vec<Value>,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountStatus {
    pub name: String,
    pub active: bool,
    pub email: String,
    pub plan: String,
    pub org: String,
    /// Aged: a window whose reset passed reads as empty.
    pub limits: Vec<LimitStatus>,
    pub limits_at: i64,
    pub stale: bool,
    pub usage_status: String,
    pub expires_at: i64,
    pub login_valid_until: i64,
    pub login_expired: Option<LoginExpired>,
    pub renewed_at: i64,
    pub disabled: bool,
    pub subscription: SubscriptionStatus,
    pub exhausted: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitStatus {
    pub kind: &'static str,
    pub label: String,
    pub used: f64,
    pub resets_at_ms: Option<i64>,
    pub aged: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LoginExpired {
    pub at: i64,
    pub reason: String,
}

/// The plan the login files and the profile endpoint say, with the computed end.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionStatus {
    pub plan: String,
    pub tier: String,
    pub org_type: String,
    pub seat: String,
    pub billing: String,
    pub status: String,
    pub started_at: String,
    pub trial_ends_at: String,
    pub trial_days: u32,
    pub extra_usage: bool,
    pub org: String,
    pub role: String,
    pub billing_label: String,
    /// `monthly`, `yearly` or `off`.
    pub period: String,
    /// ISO text; empty when nothing is known.
    pub ends_at: String,
    /// `trial`, `renewal` or `canceled`; empty when nothing is known.
    pub ends_kind: String,
    pub estimated: bool,
    pub profile_at: i64,
    pub profile_status: String,
}

/// A conversation chosen to be kept running.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueEntry {
    pub session_id: String,
    pub title: String,
    pub cwd: String,
    pub job_id: String,
    pub message: String,
    pub added_at: i64,
    pub continued_at: Option<i64>,
}

impl Service {
    pub fn status(&self) -> Result<Status, AgentError> {
        let state = self.store.state()?;
        let infos = self.infos()?;
        let policy = self.policy()?;
        let active = self.active_name()?;
        let now = self.now_ms();
        let accounts = self
            .store
            .names(super::PROVIDER)?
            .into_iter()
            .map(|name| {
                let info = infos
                    .get(&name)
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                self.account_status(&name, &info, active.as_deref(), &policy, now)
            })
            .collect();
        let history = state["history"].as_array().cloned().unwrap_or_default();
        Ok(Status {
            version: self.version,
            initialized: self.store.initialized(),
            locked: self.is_locked(),
            active,
            unknown_login: self.unknown_login.clone(),
            accounts,
            config: policy.to_value(),
            waiting: self.waiting.clone(),
            resume_queue: queue_entries(&self.state_map("resumeQueue")?),
            history: history[history.len().saturating_sub(STATUS_HISTORY)..].to_vec(),
            updated_at: now,
        })
    }

    fn account_status(
        &self,
        name: &str,
        info: &Map<String, Value>,
        active: Option<&str>,
        policy: &Policy,
        now: i64,
    ) -> AccountStatus {
        let limits = usage::age(&limits_from_json(info.get("limits")), now);
        let subscription = self.subscription(info, now);
        let limits_at = number(info, "limitsAt");
        AccountStatus {
            name: name.to_string(),
            active: active == Some(name),
            email: text(info, "email"),
            plan: subscription.plan.clone(),
            org: Some(text(info, "org"))
                .filter(|org| !org.is_empty())
                .unwrap_or_else(|| subscription.org.clone()),
            limits_at,
            stale: limits_at > 0 && now - limits_at > STALE_AFTER_MS,
            usage_status: text(info, "usageStatus"),
            expires_at: number(info, "expiresAt"),
            login_valid_until: number(info, "refreshExpiresAt"),
            login_expired: login_expired(info),
            renewed_at: number(info, "renewedAt"),
            disabled: flag(info, "disabled"),
            exhausted: exhausted(&limits, policy.switch_at),
            limits: limits.iter().map(limit_status).collect(),
            subscription,
        }
    }

    /// What the login files say about the plan, overlaid with the fresher API profile.
    fn subscription(&self, info: &Map<String, Value>, now: i64) -> SubscriptionStatus {
        let from_login = Snapshot::from_json(info.get("subscription"));
        let from_api = Snapshot::from_json(info.get("profile"));
        let snapshot = Snapshot::merge(&[from_login.as_ref(), from_api.as_ref()]);
        let word = text(info, "billingPeriod");
        let (word, period) = match parse_period(&word) {
            Some(period) => (word, period),
            None => ("monthly".to_string(), Period::Monthly),
        };
        let ending = ends(&snapshot, period, &Moment::from_millis(now));
        SubscriptionStatus {
            billing_label: snapshot.billing_label(),
            period: word,
            ends_at: ending
                .at
                .map(|moment| moment.to_string())
                .unwrap_or_default(),
            ends_kind: ending
                .kind
                .map(end_kind_word)
                .unwrap_or_default()
                .to_string(),
            estimated: ending.estimated,
            profile_at: number(info, "profileAt"),
            profile_status: text(info, "profileStatus"),
            plan: snapshot.plan,
            tier: snapshot.tier,
            org_type: snapshot.org_type,
            seat: snapshot.seat,
            billing: snapshot.billing,
            status: snapshot.status,
            started_at: snapshot.started_at,
            trial_ends_at: snapshot.trial_ends_at,
            trial_days: snapshot.trial_days,
            extra_usage: snapshot.extra_usage,
            org: snapshot.org,
            role: snapshot.role,
        }
    }

    /// Writes `status.json` (the status without history, plus a compact conversation list).
    pub(super) fn write_status(&self) -> Result<(), AgentError> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.paths.runtime_dir)
            .map_err(AgentError::internal)?;
        let mut document = serde_json::to_value(self.status()?).map_err(AgentError::internal)?;
        if let Some(root) = document.as_object_mut() {
            root.remove("history");
            let rows = self.sessions()?;
            let briefs: Vec<Value> = rows
                .iter()
                .take(STATUS_SESSIONS)
                .map(session_brief)
                .collect();
            root.insert("sessions".to_string(), Value::from(briefs));
        }
        let bytes = serde_json::to_vec_pretty(&document).map_err(AgentError::internal)?;
        write_atomic_with_mode(&self.paths.runtime_dir.join("status.json"), &bytes, 0o600)
            .map_err(AgentError::internal)
    }
}

fn limit_status(limit: &Limit) -> LimitStatus {
    LimitStatus {
        kind: limit.kind.as_str(),
        label: limit.label.clone(),
        used: limit.used,
        resets_at_ms: limit.resets_at_ms,
        aged: limit.aged,
    }
}

fn end_kind_word(kind: EndKind) -> &'static str {
    match kind {
        EndKind::Trial => "trial",
        EndKind::Renewal => "renewal",
        EndKind::Canceled => "canceled",
    }
}

/// The login-expired mark of an account, if it carries one.
pub(super) fn login_expired(info: &Map<String, Value>) -> Option<LoginExpired> {
    let mark = info.get("loginExpired").and_then(Value::as_object)?;
    Some(LoginExpired {
        at: number(mark, "at"),
        reason: text(mark, "reason"),
    })
}

fn queue_entries(queue: &Map<String, Value>) -> Vec<QueueEntry> {
    queue
        .iter()
        .filter_map(|(session_id, record)| {
            let record = record.as_object()?;
            Some(QueueEntry {
                session_id: session_id.clone(),
                title: text(record, "title"),
                cwd: text(record, "cwd"),
                job_id: text(record, "jobId"),
                message: text(record, "message"),
                added_at: number(record, "addedAt"),
                continued_at: record.get("continuedAt").and_then(Value::as_i64),
            })
        })
        .collect()
}
