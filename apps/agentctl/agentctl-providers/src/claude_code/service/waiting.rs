//! The wait: nobody can work now, the loop knows who is ready first.

use agentctl_core::policy::{Decision, OnAllExhausted, Policy};
use agentctl_core::time::Moment;
use rachi_agent::AgentError;

use super::seams::Urgency;
use super::{SAME_WAIT_MS, Service};
use crate::claude_code::sessions::Session;
use serde::Serialize;

/// Why and until when the loop waits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    /// The account that is ready first.
    pub target: Option<String>,
    /// ISO text of the reset; empty when no reset time is known.
    pub until: String,
    pub until_ms: Option<i64>,
    pub reason: String,
}

/// `HH:MM UTC` of an instant (no time zone database here: the text says UTC).
pub(super) fn utc_clock(millis: i64) -> String {
    let iso = Moment::from_millis(millis).to_string();
    format!("{} UTC", iso.get(11..16).unwrap_or("?"))
}

impl Service {
    /// Nobody can work now: remember who is ready first, say so once, and look again
    /// after the reset.
    pub(super) fn wait(
        &mut self,
        decision: &Decision,
        policy: &Policy,
        pending: &[Session],
    ) -> Result<(), AgentError> {
        let until_ms = decision.until_ms;
        let target = decision.target.as_ref().map(|id| id.name().to_string());
        self.waiting = Some(Waiting {
            target: target.clone(),
            until: until_ms.map_or_else(String::new, |at| Moment::from_millis(at).to_string()),
            until_ms,
            reason: decision.reason.clone(),
        });
        // Kept on disk, so neither a jittering reset time nor a restart repeats the notice.
        let mut state = self.store.state()?;
        let seen = state["waitNotice"].clone();
        let seen_until = seen["until"].as_i64().unwrap_or(0);
        let first = seen["target"].as_str() != target.as_deref()
            || (seen_until - until_ms.unwrap_or(0)).abs() > SAME_WAIT_MS;
        if first {
            state["waitNotice"] = serde_json::json!({
                "target": target,
                "until": until_ms.unwrap_or(0),
                "at": self.now_ms(),
            });
            self.store.save_state(state)?;
        }
        self.touch()?;
        if first {
            let when = until_ms.map_or_else(|| "?".to_string(), utc_clock);
            let mut text = format!("{}; the nearest reset is at {when}", decision.reason);
            let queued = self.state_map("resumeQueue")?.len();
            if queued > 0 {
                text.push_str(&format!(
                    "; after the reset I continue the conversations kept running: {queued}"
                ));
            }
            self.log("wait", &text)?;
            self.notify("Claude: limits exhausted", &text, Urgency::Critical);
            if policy.on_all_exhausted == OnAllExhausted::Notify {
                // Only tell the person; these stops are theirs to continue.
                for session in pending {
                    self.mark_handled(session)?;
                }
            }
        }
        let reset_passed = until_ms.is_some_and(|at| self.now_ms() >= at);
        if policy.on_all_exhausted == OnAllExhausted::Wait && reset_passed {
            // Rate limited by PROBE_MIN_INTERVAL_MS: forcing here every tick earned 429s.
            self.collect(None, false)?;
        }
        Ok(())
    }
}
