//! One pass of the loop: notes, renewals, the auto switch, the conversations kept running.

use std::collections::HashMap;

use agentctl_core::policy::{AccountSnapshot, Action, Decision, InteractiveMode, Policy, decide};
use agentctl_core::store::AccountId;
use agentctl_core::time::Moment;
use agentctl_core::usage::limits_from_json;
use rachi_agent::AgentError;

use super::meta::{flag, number};
use super::seams::{Ask, Followup, Urgency};
use super::sessions::display_title;
use super::{PROVIDER, Service};
use crate::claude_code::sessions::{Kind, Session};

/// A stop's timestamp in epoch ms; unreadable text counts as `now`.
pub(super) fn stamp_ms(at: &str, now: i64) -> i64 {
    Moment::parse(at).map_or(now, |moment| moment.millis())
}

impl Service {
    /// One pass: login notes, renewals (`keep_logins_fresh`), the auto switch
    /// (`auto_switch`), then the conversations chosen to resume after a reset. The decision
    /// is returned when the auto switch ran.
    pub fn tick(&mut self) -> Result<Option<Decision>, AgentError> {
        let policy = self.policy()?;
        let mut decision = None;
        self.note_login_stops()?;
        if policy.keep_logins_fresh && !self.is_locked() {
            self.renew_logins(&policy)?;
        }
        if policy.auto_switch && !self.is_locked() {
            decision = Some(self.auto_switch(&policy)?);
        }
        self.resume_queued(&policy)?;
        self.write_status()?;
        Ok(decision)
    }

    fn snapshots(&self) -> Result<HashMap<AccountId, AccountSnapshot>, AgentError> {
        let infos = self.infos()?;
        self.store
            .names(PROVIDER)?
            .into_iter()
            .map(|name| {
                let info = infos
                    .get(&name)
                    .and_then(serde_json::Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                let snapshot = AccountSnapshot {
                    limits: limits_from_json(info.get("limits")),
                    login_expired: info.get("loginExpired").is_some_and(|mark| !mark.is_null()),
                    disabled: flag(&info, "disabled"),
                    expires_at_ms: number(&info, "expiresAt"),
                };
                Ok((self.account(&name)?, snapshot))
            })
            .collect()
    }

    fn auto_switch(&mut self, policy: &Policy) -> Result<Decision, AgentError> {
        let active = self.sync_active()?;
        let rows = self.sessions()?;
        let pending = self.pending(&rows)?;
        let since = self.active_since()?;
        let now = self.now_ms();

        let hit_at = |session: &Session| {
            session
                .limit_stop
                .as_ref()
                .map(|stop| stamp_ms(&stop.at, now))
        };
        let fresh_hits: Vec<i64> = pending
            .iter()
            .filter_map(hit_at)
            .filter(|stamp| *stamp >= since)
            .collect();
        if !fresh_hits.is_empty()
            && let Some(name) = &active
        {
            self.collect(Some(&[name.as_str()]), false)?;
        }
        let limits_at = active.as_deref().map_or(0, |name| {
            self.info(name).map_or(0, |info| number(&info, "limitsAt"))
        });
        // A probe newer than the stop is the truth; without one the stop itself is the signal.
        let limit_hit = fresh_hits.iter().any(|stamp| limits_at < *stamp);
        let active_id = active
            .as_deref()
            .map(|name| self.account(name))
            .transpose()?;
        let decision = decide(
            PROVIDER,
            active_id.as_ref(),
            &self.snapshots()?,
            policy,
            limit_hit,
            self.now_ms(),
        );

        match (decision.action, &decision.target) {
            (Action::Switch, Some(target)) => {
                if policy.dry_run {
                    self.log_once(
                        "dry",
                        &format!("[dry run] would switch: {}", decision.reason),
                    )?;
                    return Ok(decision);
                }
                self.waiting = None;
                self.use_account(target.name(), &decision.reason)?;
                self.notify(
                    "Claude: account switched",
                    &decision.reason,
                    Urgency::Normal,
                );
                self.continue_all(&pending, policy)?;
            }
            (Action::Stay, _) => {
                self.waiting = None;
                if !pending.is_empty() {
                    self.continue_all(&pending, policy)?;
                }
            }
            _ => self.wait(&decision, policy, &pending)?,
        }
        Ok(decision)
    }

    /// Continues every conversation that stopped, as the policy says: background jobs,
    /// chosen ones and everything in `restart` mode at once; in `ask` mode after a question.
    fn continue_all(&mut self, pending: &[Session], policy: &Policy) -> Result<(), AgentError> {
        for session in pending {
            let title = display_title(session);
            if policy.dry_run {
                self.log_once("dry", &format!("[dry run] would continue '{title}'"))?;
                continue;
            }
            let watched = self
                .state_map("resumeQueue")?
                .contains_key(&session.session_id);
            if session.kind == Kind::Bg
                || policy.interactive_mode == InteractiveMode::Restart
                || watched
            {
                self.try_continue(&session.session_id, "auto switch")?;
            } else if policy.interactive_mode == InteractiveMode::Ask {
                self.mark_handled(session)?;
                self.seams.notifier.ask(Ask {
                    title: "Claude: a session hit the limit".to_string(),
                    body: format!("'{title}': restart it under the new account and continue?"),
                    actions: vec![("continue".to_string(), "Continue".to_string())],
                    followup: Followup::Continue(session.session_id.clone()),
                });
            } else {
                self.mark_handled(session)?;
            }
        }
        Ok(())
    }

    /// `continue_session` that reports a failure instead of returning it: the loop goes on.
    pub(super) fn try_continue(
        &mut self,
        session_id: &str,
        source: &str,
    ) -> Result<(), AgentError> {
        if let Err(error) = self.continue_session(session_id, None, source) {
            self.log(
                "error",
                &format!("could not continue {session_id}: {error}"),
            )?;
            self.notify(
                "Claude: could not continue",
                &error.to_string(),
                Urgency::Critical,
            );
            self.touch()?;
        }
        Ok(())
    }

    /// The person pressed a button of a notification.
    pub fn follow_up(&mut self, followup: &Followup, _choice: &str) -> Result<(), AgentError> {
        match followup {
            Followup::Continue(session_id) => self.try_continue(session_id, "auto switch"),
            Followup::SignIn => self.sign_in(),
        }
    }
}
