//! The decision of one tick of the autoswitch loop.

use std::collections::HashMap;

use super::settings::Policy;
use crate::store::AccountId;
use crate::usage::{self, Limit, WindowKind};

/// A token this close to its expiry counts as stale: the provider's tool
/// refreshes it, and a refresh token nobody has checked may be dead.
pub const FRESH_TOKEN_MS: i64 = 5 * 60_000;

/// What the loop does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// The active account has room.
    Stay,
    /// Move to `Decision::target`.
    Switch,
    /// Nobody can work now; `target` and `until_ms` say who is ready first.
    Wait,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub action: Action,
    /// The account to switch to, or for `Wait` the account that is ready first.
    pub target: Option<AccountId>,
    /// For `Wait`: when `target` is ready (epoch ms); `None` when no reset is known.
    pub until_ms: Option<i64>,
    pub reason: String,
}

impl Decision {
    fn stay() -> Decision {
        Decision {
            action: Action::Stay,
            target: None,
            until_ms: None,
            reason: String::new(),
        }
    }
}

/// What the loop knows about one account.
#[derive(Clone, Debug, Default)]
pub struct AccountSnapshot {
    /// Limits as last read (not yet aged); empty when never read.
    pub limits: Vec<Limit>,
    /// The sign-in expired: never a target, and the active one is left.
    pub login_expired: bool,
    /// The user turned the account off: same as above.
    pub disabled: bool,
    /// When the saved access token expires (epoch ms); 0 when unknown.
    pub expires_at_ms: i64,
}

impl AccountSnapshot {
    fn unusable(&self) -> bool {
        self.login_expired || self.disabled
    }
}

/// Whether the fullest window has reached `switch_at`.
pub fn exhausted(limits: &[Limit], switch_at: f64) -> bool {
    usage::peak(limits) >= switch_at
}

/// Decides for the active account of `provider`.
///
/// `accounts` may hold accounts of any provider; only those of `provider` and
/// those listed in `policy.fallback` are ever considered, as targets and as
/// the ones to wait for. An account is unusable when its sign-in expired or
/// the user turned it off: never a target, and when the active account is one
/// the loop moves off it. Accounts whose saved token still works go first.
pub fn decide(
    provider: &str,
    active: Option<&AccountId>,
    accounts: &HashMap<AccountId, AccountSnapshot>,
    policy: &Policy,
    limit_hit: bool,
    now_ms: i64,
) -> Decision {
    let reachable = |id: &AccountId| id.provider() == provider || policy.fallback.contains(id);
    let mut names: Vec<&AccountId> = accounts.keys().filter(|id| reachable(id)).collect();
    names.sort_by_key(|id| id.to_string());
    let aged: HashMap<&AccountId, Vec<Limit>> = names
        .iter()
        .map(|id| (*id, usage::age(&accounts[*id].limits, now_ms)))
        .collect();
    let is_unusable = |id: &AccountId| accounts.get(id).is_some_and(AccountSnapshot::unusable);

    let login_lost = active.is_some_and(|id| accounts.get(id).is_some_and(|a| a.login_expired));
    let switched_off = active.is_some_and(|id| accounts.get(id).is_some_and(|a| a.disabled));
    if let Some(current) = active {
        let active_full = limit_hit
            || login_lost
            || switched_off
            || aged
                .get(current)
                .is_some_and(|limits| exhausted(limits, policy.switch_at));
        if !active_full {
            return Decision::stay();
        }
    }

    let candidates = names.iter().copied().filter(|id| {
        Some(*id) != active
            && !is_unusable(id)
            && !aged[*id].is_empty()
            && !exhausted(&aged[*id], policy.switch_at)
    });
    let sort_key = |id: &AccountId| {
        let limits = &aged[id];
        let weekly = usage::window(limits, WindowKind::Weekly)
            .map_or_else(|| usage::peak(limits), |entry| entry.used);
        let stale = accounts[id].expires_at_ms <= now_ms + FRESH_TOKEN_MS;
        (stale, weekly, usage::peak(limits))
    };
    // `names` is sorted, so the first of equal keys is the smallest name.
    let best = candidates.reduce(|best, id| {
        let (best_key, key) = (sort_key(best), sort_key(id));
        let order = best_key
            .0
            .cmp(&key.0)
            .then(best_key.1.total_cmp(&key.1))
            .then(best_key.2.total_cmp(&key.2));
        if order.is_gt() { id } else { best }
    });
    if let Some(best) = best {
        let why = match active {
            None => "no active account",
            Some(_) if switched_off => "turned off",
            Some(_) if login_lost => "sign-in expired",
            Some(_) if limit_hit => "hit the limit",
            Some(_) => "limit almost used up",
        };
        let from = active.map_or_else(|| "-".to_owned(), AccountId::to_string);
        return Decision {
            action: Action::Switch,
            target: Some(best.clone()),
            until_ms: None,
            reason: format!("{from}: {why} -> {best}"),
        };
    }

    let soonest = names
        .iter()
        .copied()
        .filter(|id| !is_unusable(id))
        .filter_map(|id| {
            let ready = aged[id]
                .iter()
                .filter(|limit| limit.used >= policy.switch_at)
                .filter_map(|limit| limit.resets_at_ms)
                .max()?;
            Some((ready, id))
        })
        .reduce(|soonest, entry| if entry.0 < soonest.0 { entry } else { soonest });
    let prefix = match active {
        Some(current) if switched_off => {
            format!("account {current} is turned off and the others are")
        }
        Some(current) if login_lost => {
            format!("sign-in to {current} expired and the other accounts are")
        }
        _ => "all accounts are".to_owned(),
    };
    match soonest {
        Some((ready, id)) => Decision {
            action: Action::Wait,
            target: Some(id.clone()),
            until_ms: Some(ready),
            reason: format!("{prefix} exhausted"),
        },
        None => Decision {
            action: Action::Wait,
            target: None,
            until_ms: None,
            reason: format!("{prefix} exhausted, reset time unknown"),
        },
    }
}
