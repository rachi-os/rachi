//! Conversations: listing, finding, continuing, opening, and the ones kept running.

use std::collections::BTreeSet;

use rachi_agent::AgentError;
use serde_json::{Map, Value, json};

use super::error::no_session;
use super::meta::text;
use super::{CONTINUE_BUDGET, HOUR_MS, Service};
use crate::claude_code::sessions::{
    Activity, Kind, OfflineRecord, Session, Step, Stop, continue_plan, list_sessions, offline,
    open_plan,
};

/// A conversation and whether it is kept running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRow {
    pub session: Session,
    pub queued: bool,
}

impl SessionRow {
    /// The few fields a client of the daemon (and `status.json`) shows of a conversation.
    pub fn brief(&self) -> Value {
        session_brief(self)
    }
}

/// What `open_session` found and did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub session: Session,
    /// The window was already open and is brought forward; otherwise a terminal is started.
    pub focused: bool,
}

/// The few fields of a conversation `status.json` carries.
pub(super) fn session_brief(row: &SessionRow) -> Value {
    let session = &row.session;
    json!({
        "sessionId": session.session_id,
        "name": session.name,
        "kind": match session.kind { Kind::Bg => "bg", Kind::Interactive => "interactive" },
        "live": session.live,
        "activity": activity_word(session.activity),
        "gist": session.gist,
        "lastActiveAt": session.last_active_at,
        "queued": row.queued,
    })
}

fn activity_word(activity: Activity) -> &'static str {
    match activity {
        Activity::Working => "working",
        Activity::Limit => "limit",
        Activity::Login => "login",
        Activity::Waiting => "waiting",
        Activity::Idle => "idle",
    }
}

/// Why the conversation stopped and can be continued: a limit, or a sign-in that expired.
pub(super) fn stop_of(session: &Session) -> Option<&Stop> {
    session.limit_stop.as_ref().or(session.login_stop.as_ref())
}

fn offline_record(record: &Value) -> OfflineRecord {
    OfflineRecord {
        cwd: record["cwd"].as_str().unwrap_or_default().to_string(),
        job_id: record["jobId"].as_str().unwrap_or_default().to_string(),
    }
}

impl Service {
    pub(super) fn live_sessions(&self) -> Vec<Session> {
        list_sessions(&self.dirs, self.seams.processes.as_ref())
    }

    /// A conversation of the queue whose process is gone, from its transcript.
    pub(super) fn offline_session(
        &self,
        session_id: &str,
        record: Option<&Value>,
    ) -> Option<Session> {
        offline(&self.dirs, session_id, record.map(offline_record).as_ref())
    }

    /// Running conversations, then the chosen ones whose process is gone.
    pub fn sessions(&self) -> Result<Vec<SessionRow>, AgentError> {
        let queue = self.state_map("resumeQueue")?;
        let live = self.live_sessions();
        let seen: BTreeSet<String> = live.iter().map(|item| item.session_id.clone()).collect();
        let mut rows: Vec<SessionRow> = live
            .into_iter()
            .map(|session| SessionRow {
                queued: queue.contains_key(&session.session_id),
                session,
            })
            .collect();
        for (session_id, record) in &queue {
            if !seen.contains(session_id)
                && let Some(session) = self.offline_session(session_id, Some(record))
            {
                rows.push(SessionRow {
                    session,
                    queued: true,
                });
            }
        }
        Ok(rows)
    }

    /// A conversation by id or its first characters: live first, then the queue.
    fn find(&self, session_id: &str) -> Result<Option<Session>, AgentError> {
        let live = self.live_sessions();
        let queue = self.state_map("resumeQueue")?;
        let ids: BTreeSet<&str> = live
            .iter()
            .map(|item| item.session_id.as_str())
            .chain(queue.keys().map(String::as_str))
            .collect();
        let matches: Vec<&str> = if ids.contains(session_id) {
            vec![session_id]
        } else if session_id.is_empty() {
            Vec::new()
        } else {
            ids.iter()
                .copied()
                .filter(|id| id.starts_with(session_id))
                .collect()
        };
        let found = match matches.as_slice() {
            [] => return Ok(None),
            [one] => *one,
            _ => {
                return Err(AgentError::invalid_input(format!(
                    "{session_id:?} matches several conversations: give more characters"
                )));
            }
        };
        if let Some(session) = live.iter().find(|item| item.session_id == found) {
            return Ok(Some(session.clone()));
        }
        Ok(self.offline_session(found, queue.get(found)))
    }

    fn require(&self, session_id: &str) -> Result<Session, AgentError> {
        self.find(session_id)?.ok_or_else(|| no_session(session_id))
    }

    /// Restarts a conversation under the live login and sends it a message: `message`,
    /// else the one chosen with it, else the policy's.
    pub fn continue_session(
        &mut self,
        session_id: &str,
        message: Option<&str>,
        source: &str,
    ) -> Result<Session, AgentError> {
        let found = self.require(session_id)?;
        let queue = self.state_map("resumeQueue")?;
        let queued = queue
            .get(&found.session_id)
            .map(|record| text(record.as_object().unwrap_or(&Map::new()), "message"))
            .unwrap_or_default();
        let text = message
            .filter(|given| !given.is_empty())
            .map(str::to_string)
            .or_else(|| Some(queued).filter(|saved| !saved.is_empty()))
            .map_or_else(|| self.policy().map(|policy| policy.continue_message), Ok)?;
        let steps = continue_plan(&found, &text, &self.seams.launcher);
        self.mark_handled(&found)?;
        self.seams.runner.run(&steps)?;
        let title = display_title(&found);
        self.watched_ran(&found.session_id)?;
        let mut extra = Map::new();
        extra.insert(
            "sessionId".to_string(),
            Value::from(found.session_id.clone()),
        );
        self.log_with(
            "continue",
            &format!("continued conversation '{title}' ({source})"),
            extra,
        )?;
        self.touch()?;
        Ok(found)
    }

    /// Brings the conversation's window forward, or opens it in a terminal.
    pub fn open_session(
        &mut self,
        session_id: &str,
        new_window: bool,
    ) -> Result<Opened, AgentError> {
        let found = self.require(session_id)?;
        let steps: Vec<Step> = open_plan(
            &found,
            new_window,
            self.seams.windows.as_ref(),
            self.seams.processes.as_ref(),
            &self.seams.launcher,
        )
        .map_err(|error| AgentError::invalid_input(error.to_string()))?;
        self.seams.runner.run(&steps)?;
        let focused = matches!(steps.first(), Some(Step::FocusWindow { .. }));
        Ok(Opened {
            session: found,
            focused,
        })
    }

    /// Keeps (or stops keeping) a conversation running: continues it after every limit stop.
    pub fn resume_after_reset(
        &mut self,
        session_id: &str,
        on: bool,
        message: Option<&str>,
    ) -> Result<SessionRow, AgentError> {
        let found = self.require(session_id)?;
        let sid = found.session_id.clone();
        let title = [&found.name, &found.cwd]
            .into_iter()
            .find(|candidate| !candidate.is_empty())
            .cloned()
            .unwrap_or_else(|| sid.chars().take(8).collect());
        let mut state = self.store.state()?;
        if on {
            state["resumeQueue"][&sid] = json!({
                "title": title,
                "cwd": found.cwd,
                "jobId": found.job_id,
                "message": message.unwrap_or_default().trim(),
                "addedAt": self.now_ms(),
            });
            if let Some(record) = state["handled"][&sid].as_object_mut() {
                record.remove("stopUuid");
            }
        } else if let Some(queue) = state["resumeQueue"].as_object_mut() {
            queue.remove(&sid);
        }
        self.store.save_state(state)?;
        let verb = if on {
            "keeping it running: will continue after every limit"
        } else {
            "no longer keeping it running"
        };
        let mut extra = Map::new();
        extra.insert("sessionId".to_string(), Value::from(sid));
        self.log_with("queue", &format!("'{title}': {verb}"), extra)?;
        self.touch()?;
        Ok(SessionRow {
            session: found,
            queued: on,
        })
    }

    pub(super) fn watched_ran(&self, session_id: &str) -> Result<(), AgentError> {
        let mut state = self.store.state()?;
        if let Some(record) = state["resumeQueue"][session_id].as_object_mut() {
            record.insert("continuedAt".to_string(), Value::from(self.now_ms()));
            self.store.save_state(state)?;
        }
        Ok(())
    }

    /// Remembers that the current stop was dealt with, and counts the attempt.
    pub(super) fn mark_handled(&self, session: &Session) -> Result<(), AgentError> {
        let mut state = self.store.state()?;
        let record = state["handled"][&session.session_id].clone();
        let now = self.now_ms();
        let mut attempts = recent_attempts(&record, now);
        attempts.push(Value::from(now));
        let stop_uuid = stop_of(session).map_or_else(
            || record["stopUuid"].as_str().unwrap_or_default().to_string(),
            |stop| stop.uuid.clone(),
        );
        state["handled"][&session.session_id] =
            json!({"stopUuid": stop_uuid, "attempts": attempts});
        self.store.save_state(state)
    }

    /// The conversations stopped by something nobody dealt with yet.
    pub(super) fn pending(&self, sessions: &[SessionRow]) -> Result<Vec<Session>, AgentError> {
        let handled = self.state_map("handled")?;
        let now = self.now_ms();
        Ok(sessions
            .iter()
            .map(|row| &row.session)
            .filter(|session| {
                let Some(stop) = stop_of(session) else {
                    return false;
                };
                let record = handled
                    .get(&session.session_id)
                    .cloned()
                    .unwrap_or(Value::Null);
                let used_up = recent_attempts(&record, now).len() >= CONTINUE_BUDGET;
                record["stopUuid"].as_str() != Some(stop.uuid.as_str()) && !used_up
            })
            .cloned()
            .collect())
    }
}

/// The attempts of the last hour of a `handled` record.
pub(super) fn recent_attempts(record: &Value, now: i64) -> Vec<Value> {
    record["attempts"]
        .as_array()
        .map(|stamps| {
            stamps
                .iter()
                .filter(|stamp| stamp.as_i64().is_some_and(|at| now - at < HOUR_MS))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn display_title(session: &Session) -> String {
    if session.name.is_empty() {
        session.cwd.clone()
    } else {
        session.name.clone()
    }
}
