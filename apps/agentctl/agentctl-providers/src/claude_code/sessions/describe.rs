//! One conversation as the UI shows it, and the list of the live ones.

use std::fs;
use std::time::UNIX_EPOCH;

use serde_json::Value;

use super::SessionDirs;
use super::processes::Processes;
use super::stops::{Activity, Stop, activity, limit_stop, login_stop};
use super::transcript::{find_transcript, first_prompt, head_entries, tail_facts};

const GIST_CHARS: usize = 160;

/// A background job (`bg`, resumed with `claude --bg`) or a conversation in a terminal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Bg,
    Interactive,
}

/// A conversation as the UI shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub pid: u32,
    /// `false`: the process is gone, only the transcript is left.
    pub live: bool,
    pub session_id: String,
    pub job_id: String,
    pub kind: Kind,
    pub cwd: String,
    pub name: String,
    pub status: String,
    pub activity: Activity,
    /// What it is about: the job's intent or the first prompt.
    pub gist: String,
    /// What it does now: the job's detail or the latest prompt.
    pub detail: String,
    /// Milliseconds since the epoch.
    pub last_active_at: u64,
    pub updated_at: u64,
    pub limit_stop: Option<Stop>,
    pub login_stop: Option<Stop>,
}

/// What Claude Code writes in `sessions/<n>.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInfo {
    pub pid: u32,
    pub session_id: String,
    pub cwd: String,
    /// `bg` unless it says otherwise.
    pub kind: String,
    pub job_id: String,
    pub status: String,
    pub name: String,
    pub updated_at: u64,
    pub started_at: u64,
}

impl SessionInfo {
    /// `None` when the value is not an object.
    pub fn from_json(value: &Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        let text = |key: &str| value[key].as_str().unwrap_or_default().to_string();
        let number = |key: &str| value[key].as_u64().unwrap_or(0);
        Some(Self {
            pid: u32::try_from(number("pid")).unwrap_or(0),
            session_id: text("sessionId"),
            cwd: text("cwd"),
            kind: value["kind"].as_str().unwrap_or("bg").to_string(),
            job_id: text("jobId"),
            status: text("status"),
            name: text("name"),
            updated_at: number("updatedAt"),
            started_at: number("startedAt"),
        })
    }

    fn updated_or_started(&self) -> u64 {
        if self.updated_at > 0 {
            self.updated_at
        } else {
            self.started_at
        }
    }
}

/// What the agents view knows about a background job.
#[derive(Default)]
struct JobState {
    tempo: String,
    intent: String,
    detail: String,
    name: String,
}

fn job_state(dirs: &SessionDirs, job_id: &str) -> JobState {
    if job_id.is_empty() || job_id.contains(['/', '\\']) {
        return JobState::default();
    }
    let value: Value = fs::read_to_string(dirs.jobs.join(job_id).join("state.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let text = |key: &str| value[key].as_str().unwrap_or_default().to_string();
    JobState {
        tempo: text("tempo"),
        intent: text("intent"),
        detail: text("detail"),
        name: text("name"),
    }
}

/// Collapses whitespace and cuts to `limit` characters, ending in `…`.
pub fn clip(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= limit {
        return flat;
    }
    let cut: String = flat.chars().take(limit.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

fn first_non_empty<'text>(options: &[&'text str]) -> &'text str {
    options
        .iter()
        .copied()
        .find(|text| !text.is_empty())
        .unwrap_or("")
}

fn modified_millis(path: &std::path::Path) -> Option<u64> {
    let elapsed = fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?;
    u64::try_from(elapsed.as_millis()).ok()
}

/// One conversation as the UI shows it: what it is about, what it does now,
/// when it last ran. `live` false drops the process facts.
fn describe(dirs: &SessionDirs, info: &SessionInfo, live: bool) -> Session {
    let transcript = find_transcript(dirs, &info.session_id, &info.cwd);
    let facts = transcript.as_deref().map(tail_facts).unwrap_or_default();
    let stop = limit_stop(facts.entry.as_ref());
    let login = if stop.is_some() {
        None
    } else {
        login_stop(facts.entry.as_ref())
    };
    let job = job_state(dirs, &info.job_id);
    let status = if live {
        info.status.clone()
    } else {
        String::new()
    };
    let updated_at = info.updated_or_started();
    let last_active_at = transcript
        .as_deref()
        .and_then(modified_millis)
        .map_or(updated_at, |modified| modified.max(updated_at));
    let gist = match (job.intent.is_empty(), &transcript) {
        (false, _) => job.intent.clone(),
        (true, Some(path)) => first_prompt(path),
        (true, None) => String::new(),
    };
    Session {
        pid: if live { info.pid } else { 0 },
        live,
        session_id: info.session_id.clone(),
        job_id: info.job_id.clone(),
        kind: if info.kind == "bg" {
            Kind::Bg
        } else {
            Kind::Interactive
        },
        cwd: info.cwd.clone(),
        name: first_non_empty(&[&info.name, &facts.title, &job.name]).to_string(),
        activity: activity(
            &status,
            &job.tempo,
            &job.detail,
            stop.as_ref(),
            login.as_ref(),
        ),
        status,
        gist: clip(&gist, GIST_CHARS),
        detail: clip(
            first_non_empty(&[&job.detail, &facts.last_prompt]),
            GIST_CHARS,
        ),
        last_active_at,
        updated_at,
        limit_stop: stop,
        login_stop: login,
    }
}

/// The running conversations, working ones first, the most recent first within
/// the same activity. Files that are not a session or whose process is gone are skipped.
pub fn list_sessions(dirs: &SessionDirs, processes: &dyn Processes) -> Vec<Session> {
    let Ok(entries) = fs::read_dir(&dirs.sessions) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .filter_map(|entry| entry.ok().map(|found| found.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    files.sort();
    let mut found: Vec<Session> = files
        .iter()
        .filter_map(|file| {
            let value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
            SessionInfo::from_json(&value)
        })
        .filter(|info| processes.alive(info.pid))
        .map(|info| describe(dirs, &info, true))
        .collect();
    found.sort_by_key(|session| (session.activity, std::cmp::Reverse(session.last_active_at)));
    found
}

/// What is known about a conversation outside its transcript.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfflineRecord {
    pub cwd: String,
    pub job_id: String,
}

/// A conversation whose process is gone, from its transcript; it is resumed as
/// a background job. `None` when there is no transcript.
pub fn offline(
    dirs: &SessionDirs,
    session_id: &str,
    record: Option<&OfflineRecord>,
) -> Option<Session> {
    let record = record.cloned().unwrap_or_default();
    let transcript = find_transcript(dirs, session_id, &record.cwd)?;
    let cwd = if record.cwd.is_empty() {
        head_entries(&transcript)
            .find_map(|entry| {
                entry["cwd"]
                    .as_str()
                    .filter(|text| !text.is_empty())
                    .map(String::from)
            })
            .unwrap_or_default()
    } else {
        record.cwd
    };
    let info = SessionInfo {
        session_id: session_id.to_string(),
        cwd,
        kind: "bg".to_string(),
        job_id: record.job_id,
        ..SessionInfo::default()
    };
    Some(describe(dirs, &info, false))
}
