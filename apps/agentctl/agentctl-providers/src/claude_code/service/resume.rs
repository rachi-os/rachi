//! The conversations kept running: continued once when chosen, then after every limit stop.

use std::collections::HashMap;

use agentctl_core::policy::{Policy, exhausted};
use agentctl_core::usage::{age, limits_from_json};
use rachi_agent::AgentError;
use serde_json::Value;

use super::meta::number;
use super::seams::Urgency;
use super::sessions::{recent_attempts, stop_of};
use super::tick::stamp_ms;
use super::{CONTINUE_BUDGET, Service};
use crate::claude_code::sessions::Activity;

impl Service {
    /// Keeps the chosen conversations running.
    ///
    /// A chosen conversation is continued once when it is chosen (unless it already runs),
    /// then again after every new limit stop, as soon as the active account has room: after
    /// a switch, or after the reset when there is nothing to switch to. Each stop is
    /// continued once, at most `CONTINUE_BUDGET` times an hour.
    pub(super) fn resume_queued(&mut self, policy: &Policy) -> Result<(), AgentError> {
        let queue = self.state_map("resumeQueue")?;
        if queue.is_empty() {
            return Ok(());
        }
        let Some(active) = self.sync_active()? else {
            return Ok(());
        };
        let info = self.info(&active)?;
        let now = self.now_ms();
        let limits = age(&limits_from_json(info.get("limits")), now);
        let signed_out = info.get("loginExpired").is_some_and(|mark| !mark.is_null());
        if signed_out || exhausted(&limits, policy.switch_at) {
            return Ok(());
        }
        let limits_at = number(&info, "limitsAt");
        let live: HashMap<String, _> = self
            .live_sessions()
            .into_iter()
            .map(|session| (session.session_id.clone(), session))
            .collect();
        let handled = self.state_map("handled")?;
        for (session_id, record) in &queue {
            let session = live
                .get(session_id)
                .cloned()
                .or_else(|| self.offline_session(session_id, Some(record)));
            let title = record["title"]
                .as_str()
                .filter(|text| !text.is_empty())
                .map_or_else(|| session_id.chars().take(8).collect(), str::to_string);
            let Some(session) = session else { continue };
            if session.activity == Activity::Working {
                continue;
            }
            let done = handled.get(session_id).unwrap_or(&Value::Null);
            if let Some(stop) = stop_of(&session) {
                if done["stopUuid"].as_str() == Some(stop.uuid.as_str()) {
                    continue; // this stop was already continued; wait for the next one
                }
                if limits_at < stamp_ms(&stop.at, now) {
                    continue; // no probe since the stop: room is not proven yet
                }
            } else if record["continuedAt"].as_i64().is_some_and(|at| at != 0) {
                continue; // finished its work without a limit: nothing to resume
            }
            if recent_attempts(done, now).len() >= CONTINUE_BUDGET {
                self.log_once(
                    "queue",
                    &format!(
                        "'{title}': already {CONTINUE_BUDGET} continuations this hour, waiting"
                    ),
                )?;
                continue;
            }
            if policy.dry_run {
                self.log_once(
                    "dry",
                    &format!("[dry run] would continue '{title}', which is kept running"),
                )?;
                continue;
            }
            match self.continue_session(session_id, None, "kept running") {
                Ok(_) => self.notify(
                    "Claude: conversation continued",
                    &format!("'{title}' - there is room under the limit again"),
                    Urgency::Normal,
                ),
                Err(error) => {
                    // The stop is marked handled before the run, so a broken resume waits
                    // for the next stop.
                    self.watched_ran(session_id)?;
                    let mut extra = serde_json::Map::new();
                    extra.insert("sessionId".to_string(), Value::from(session_id.clone()));
                    self.log_with(
                        "error",
                        &format!("could not continue '{title}': {error}"),
                        extra,
                    )?;
                    self.touch()?;
                    self.notify(
                        "Claude: could not continue",
                        &format!("'{title}': {error}"),
                        Urgency::Critical,
                    );
                }
            }
        }
        Ok(())
    }
}
