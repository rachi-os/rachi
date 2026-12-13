//! Sign-ins that expire, and keeping the saved ones fresh.

use agentctl_core::policy::Policy;
use agentctl_core::provider::Provider as _;
use rachi_agent::AgentError;
use serde_json::{Map, Value, json};

use super::Service;
use super::meta::{flag, number};
use super::seams::{Ask, Followup};
use super::tick::stamp_ms;
use super::waiting::utc_clock;
use crate::claude_code::renew::{Outcome, renew};
use crate::claude_code::sessions::Step;

fn account_extra(name: &str) -> Map<String, Value> {
    let mut extra = Map::new();
    extra.insert("account".to_string(), Value::from(name));
    extra
}

impl Service {
    /// A conversation that stopped with "Login expired" under the active account marks it.
    pub(super) fn note_login_stops(&mut self) -> Result<(), AgentError> {
        let Some(active) = self.sync_active()? else {
            return Ok(());
        };
        let info = self.info(&active)?;
        let marked_at = info
            .get("loginExpired")
            .and_then(Value::as_object)
            .map_or(0, |mark| number(mark, "at") + 1);
        // Stops older than the mark, or than a later good login, are already dealt with.
        let seen = self
            .active_since()?
            .max(marked_at)
            .max(number(&info, "loginOkAt"));
        let now = self.now_ms();
        let latest = self
            .live_sessions()
            .into_iter()
            .filter_map(|session| session.login_stop)
            .map(|stop| (stamp_ms(&stop.at, now), stop.text))
            .filter(|(stamp, _)| *stamp >= seen)
            .max_by_key(|(stamp, _)| *stamp);
        if let Some((stamp, text)) = latest {
            self.login_expired(&active, stamp, &format!("conversation stopped: {text}"))?;
        }
        Ok(())
    }

    pub(super) fn login_expired(
        &mut self,
        name: &str,
        at: i64,
        reason: &str,
    ) -> Result<(), AgentError> {
        self.patch(
            name,
            json!({ "loginExpired": { "at": at, "reason": reason } }),
        )?;
        self.log_with(
            "login",
            &format!("the login to {name} expired: sign in again ({reason})"),
            account_extra(name),
        )?;
        self.touch()?;
        self.seams.notifier.ask(Ask {
            title: "Claude: login expired".to_string(),
            body: format!(
                "Account {name}: Claude Code asks to sign in again. Sign in with it and agentctl saves the login itself."
            ),
            actions: vec![("login".to_string(), "Sign in".to_string())],
            followup: Followup::SignIn,
        });
        Ok(())
    }

    /// A refreshed login of a marked account clears the mark.
    pub(super) fn login_ok(&self, name: &str) -> Result<(), AgentError> {
        let info = self.info(name)?;
        if info.get("loginExpired").is_some_and(|mark| !mark.is_null()) {
            self.patch(
                name,
                json!({ "loginExpired": null, "loginOkAt": self.now_ms() }),
            )?;
            self.log_with(
                "login",
                &format!("the login to {name} works again"),
                account_extra(name),
            )?;
        }
        Ok(())
    }

    /// A terminal with `claude auth login`; the new login is picked up by `sync_active`.
    pub fn sign_in(&mut self) -> Result<(), AgentError> {
        let home = self
            .claude
            .paths()
            .claude_json
            .parent()
            .map(|folder| folder.to_string_lossy().into_owned())
            .unwrap_or_default();
        let command = vec![
            self.seams.launcher.claude.clone(),
            "auth".into(),
            "login".into(),
        ];
        let argv = self.seams.launcher.terminal.argv(&home, &command);
        self.seams.runner.run(&[Step::Spawn { argv, cwd: home }])
    }

    /// Has Claude Code itself refresh every inactive login now and then, in a throwaway
    /// config dir. Keeps the stored refresh tokens alive and finds a dead one before a
    /// switch relies on it.
    pub(super) fn renew_logins(&mut self, policy: &Policy) -> Result<(), AgentError> {
        let active = self.sync_active()?;
        let infos = self.infos()?;
        let key = self.need_key()?;
        for name in self.store.names(super::PROVIDER)? {
            let info = infos
                .get(&name)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let signed_out = info.get("loginExpired").is_some_and(|mark| !mark.is_null());
            if active.as_deref() == Some(&name) || signed_out || flag(&info, "disabled") {
                continue;
            }
            let due_after = number(&info, "renewTriedAt") + policy.renew_interval_sec as i64 * 1000;
            if self.now_ms() < due_after {
                continue;
            }
            self.patch(&name, json!({ "renewTriedAt": self.now_ms() }))?;
            if policy.dry_run {
                self.log_once("dry", &format!("[dry run] would renew the login of {name}"))?;
                continue;
            }
            let id = self.account(&name)?;
            let stored = agentctl_core::provider::Login::new(self.store.load_login(&key, &id)?);
            match renew(
                &self.paths.runtime_dir,
                &stored,
                self.seams.renewer.as_ref(),
            ) {
                Outcome::Renewed(login) => {
                    self.store.save_login(&key, &id, login.value())?;
                    let identity = self.claude.identity(&login);
                    self.patch(
                        &name,
                        json!({
                            "expiresAt": identity.expires_at,
                            "refreshExpiresAt": identity.refresh_expires_at,
                            "renewedAt": self.now_ms(),
                        }),
                    )?;
                    let until = utc_clock(i64::try_from(identity.expires_at).unwrap_or(0));
                    self.log_with(
                        "renew",
                        &format!("renewed the login of {name} until {until}"),
                        account_extra(&name),
                    )?;
                    self.touch()?;
                }
                Outcome::Expired(_) => {
                    self.login_expired(&name, self.now_ms(), "renewing the login failed")?;
                }
                Outcome::Failed(detail) => {
                    self.log_once(
                        "error",
                        &format!("the login of {name} was not renewed: {detail}"),
                    )?;
                }
            }
        }
        Ok(())
    }
}
