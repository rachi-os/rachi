//! Reading the usage limits of every account, and the plan when that is stale.

use agentctl_core::provider::{Login, Provider as _};
use rachi_agent::AgentError;
use serde_json::json;

use super::meta::{number, text};
use super::status::Status;
use super::{PROBE_MIN_INTERVAL_MS, PROFILE_MIN_INTERVAL_MS, Service};
use crate::claude_code::OAUTH_KEY;
use crate::claude_code::profile::{self, Probe};
use crate::claude_code::usage::{self, UsageProbe};

/// One account to ask: its access token and whether the plan is asked too.
struct Job {
    name: String,
    token: String,
    want_plan: bool,
}

impl Service {
    /// Usage limits for every account, and the subscription plan when it is stale.
    ///
    /// A sweep (`names` omitted or empty) leaves turned-off accounts alone; naming one
    /// still probes it, so the refresh button of a disabled card works. Without `force` an
    /// account probed less than a minute ago is skipped.
    pub fn collect(&mut self, names: Option<&[&str]>, force: bool) -> Result<Status, AgentError> {
        let named = names.is_some_and(|list| !list.is_empty());
        let targets: Vec<String> = match names.filter(|list| !list.is_empty()) {
            Some(list) => list.iter().map(ToString::to_string).collect(),
            None => self.store.names(super::PROVIDER)?,
        };
        let active = self.active_name()?;
        let infos = self.infos()?;
        let now = self.now_ms();
        let mut jobs = Vec::new();
        for name in targets {
            let info = infos
                .get(&name)
                .and_then(|value| value.as_object())
                .cloned()
                .unwrap_or_default();
            if info.get("disabled").and_then(|flag| flag.as_bool()) == Some(true) && !named {
                continue;
            }
            if !force && now - number(&info, "probedAt") < PROBE_MIN_INTERVAL_MS {
                continue;
            }
            let (token, expires) = self.token_for(&name, active.as_deref() == Some(&name))?;
            if token.is_empty() {
                continue;
            }
            if expires > 0 && expires <= now {
                self.patch(
                    &name,
                    json!({ "usageStatus": "login expired - data from the last snapshot" }),
                )?;
                continue;
            }
            let stale_plan = now - number(&info, "profileTriedAt") >= PROFILE_MIN_INTERVAL_MS;
            jobs.push(Job {
                name,
                token,
                want_plan: force || stale_plan,
            });
        }
        let touched = !jobs.is_empty();
        for job in jobs {
            let found = usage::probe(&job.token, self.seams.usage.as_ref());
            let plan = job
                .want_plan
                .then(|| profile::probe(&job.token, self.seams.profile.as_ref()));
            self.apply(&job.name, found, plan)?;
        }
        if touched {
            self.touch()?;
        }
        self.status()
    }

    fn apply(&self, name: &str, found: UsageProbe, plan: Option<Probe>) -> Result<(), AgentError> {
        let now = self.now_ms();
        match found {
            UsageProbe::Found(limits) => self.patch(
                name,
                json!({
                    "limits": limits.iter().map(|limit| limit.to_json()).collect::<Vec<_>>(),
                    "limitsAt": now,
                    "probedAt": now,
                    "usageStatus": "",
                }),
            )?,
            UsageProbe::Failed { error, .. } => {
                self.patch(name, json!({ "probedAt": now, "usageStatus": error }))?;
            }
        }
        match plan {
            None => Ok(()),
            Some(Probe::Found(snapshot)) => self.patch(
                name,
                json!({
                    "profile": snapshot.to_json(),
                    "profileAt": now,
                    "profileTriedAt": now,
                    "profileStatus": "",
                }),
            ),
            Some(Probe::Failed { error, .. }) => self.patch(
                name,
                json!({ "profileTriedAt": now, "profileStatus": error }),
            ),
        }
    }

    /// The access token to ask with and when it expires: the live one for the active
    /// account, the saved one otherwise (empty while locked).
    fn token_for(&self, name: &str, is_active: bool) -> Result<(String, i64), AgentError> {
        let from_login = |login: &Login| {
            let oauth = login.value()[OAUTH_KEY]
                .as_object()
                .cloned()
                .unwrap_or_default();
            (text(&oauth, "accessToken"), number(&oauth, "expiresAt"))
        };
        if is_active && let Some(live) = self.claude.read_live()? {
            return Ok(from_login(&live));
        }
        match &self.key {
            None => Ok((String::new(), 0)),
            Some(key) => {
                let stored = self.store.load_login(key, &self.account(name)?)?;
                Ok(from_login(&Login::new(stored)))
            }
        }
    }
}
