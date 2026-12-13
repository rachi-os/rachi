//! `agentctl migrate ccswitch` (10.2): copies the accounts of ccswitch into the
//! agentctl store.
//!
//! - The files of ccswitch are only read, never changed or removed.
//! - The master key is opened once (see [`CcswitchKeyOpener`]) and checked
//!   against ccswitch's `check.enc` before anything is written. Its value (not
//!   the `master.cred` file) becomes the agentctl key.
//! - An account `<name>` becomes `claude-code/<name>`, re-sealed under the AAD
//!   `claude-code/<name>`; its meta entry and the active account move too, the
//!   history is appended with `"from": "ccswitch"`.
//! - Running it again changes nothing: an account that is there with the same
//!   login is `unchanged`, with another login a `conflict` that stays as it is.

mod errors;
mod opener;
mod report;
mod source;
#[cfg(test)]
mod tests;

use rachi_agent::AgentError;
use serde_json::{Map, Value};

use crate::crypto::Key;
use crate::keys::KeySource;
use crate::store::{AccountId, Store};

pub use errors::ALL as ERRORS;
pub use opener::{CcswitchKeyOpener, CredOpener};
pub use report::{AccountStatus, ActiveStatus, KeyStatus, MigrationReport};
pub use source::CcswitchDir;

use errors::KEY_CONFLICT;
use source::SourceAccount;

const PROVIDER: &str = "claude-code";
const ORIGIN: &str = "ccswitch";

/// Copies every account of `source` into `target`. With `dry_run` nothing is
/// written, and the report says what would be.
///
/// # Errors
/// `migrate.*` ids (see [`ERRORS`]) before any write when the source is
/// missing, the key cannot be opened or does not fit, or agentctl has another
/// key; store errors otherwise.
pub fn migrate_ccswitch(
    source: &CcswitchDir,
    target: &Store,
    key_source: &dyn KeySource,
    opener: &dyn CcswitchKeyOpener,
    dry_run: bool,
) -> Result<MigrationReport, AgentError> {
    let key = opener.open(&source.master_cred())?;
    source.verify(&key)?;
    let accounts = source.accounts(&key)?;
    let source_state = source.state()?;

    let key_status = reconcile_key(&key, target, key_source, dry_run)?;
    if target.initialized() {
        target.verify(&key)?;
    } else if !dry_run {
        target.initialize(&key)?;
    }

    let mut report_accounts = Vec::new();
    let mut usable = Vec::new();
    for account in &accounts {
        let status = account_status(target, &key, account)?;
        report_accounts.push((account.id.name().to_owned(), status));
        if status != AccountStatus::Conflict {
            usable.push((account, status));
        }
    }
    if !dry_run {
        for (account, status) in &usable {
            if *status == AccountStatus::Migrated {
                target.save_login(&key, &account.id, &account.login)?;
            }
            sync_meta(target, account)?;
        }
    }

    let moved = move_state(target, &source_state, &report_accounts, dry_run)?;
    Ok(MigrationReport {
        dry_run,
        key: key_status,
        accounts: report_accounts,
        active: moved.active,
        active_status: moved.active_status,
        history_added: moved.history_added,
    })
}

/// Puts `key` into the key source when it has none; refuses another key when a
/// store exists (two different keys: the user decides).
fn reconcile_key(
    key: &Key,
    target: &Store,
    key_source: &dyn KeySource,
    dry_run: bool,
) -> Result<KeyStatus, AgentError> {
    match key_source.load()? {
        Some(existing) if existing == *key => Ok(KeyStatus::Same),
        Some(_) if target.initialized() => Err(AgentError::new(
            KEY_CONFLICT,
            "agentctl has a store under another key than ccswitch's; \
             decide which to keep, then remove the other",
        )),
        _ => {
            if !dry_run {
                key_source.store(key)?;
            }
            Ok(KeyStatus::Stored)
        }
    }
}

fn account_status(
    target: &Store,
    key: &Key,
    account: &SourceAccount,
) -> Result<AccountStatus, AgentError> {
    if !target.exists(&account.id) {
        return Ok(AccountStatus::Migrated);
    }
    let existing = target.load_login(key, &account.id)?;
    Ok(
        if without_stamp(&existing) == without_stamp(&account.login) {
            AccountStatus::Unchanged
        } else {
            AccountStatus::Conflict
        },
    )
}

/// The login without `savedAt`, which the store stamps anew on every save.
fn without_stamp(login: &Value) -> Value {
    let mut copy = login.clone();
    if let Some(object) = copy.as_object_mut() {
        object.remove("savedAt");
    }
    copy
}

/// Merges the ccswitch meta entry into the target's, writing only on a change.
fn sync_meta(target: &Store, account: &SourceAccount) -> Result<(), AgentError> {
    let Some(fields) = account.meta.as_object() else {
        return Ok(());
    };
    let current = target.meta()?;
    let existing = &current["accounts"][PROVIDER][account.id.name()];
    if fields
        .iter()
        .all(|(name, value)| existing.get(name) == Some(value))
    {
        return Ok(());
    }
    target.update_account_meta(&account.id, fields)
}

struct MovedState {
    active: Option<String>,
    active_status: ActiveStatus,
    history_added: usize,
}

/// Moves `active` (when agentctl names none) and appends the history entries
/// agentctl does not have yet.
fn move_state(
    target: &Store,
    source_state: &Value,
    accounts: &[(String, AccountStatus)],
    dry_run: bool,
) -> Result<MovedState, AgentError> {
    let mut state = target.state()?;
    let active = source_state["active"].as_str().map(str::to_owned);
    let current = state["active"][PROVIDER].as_str().map(str::to_owned);
    let usable = |name: &str| {
        accounts
            .iter()
            .any(|(account, status)| account == name && *status != AccountStatus::Conflict)
    };
    let active_status = match (&active, &current) {
        (None, _) => ActiveStatus::None,
        (Some(name), _) if !usable(name) => ActiveStatus::Kept,
        (Some(name), Some(existing)) if name == existing => ActiveStatus::Unchanged,
        (Some(_), Some(_)) => ActiveStatus::Kept,
        (Some(name), None) => {
            AccountId::new(PROVIDER, name)?;
            state["active"][PROVIDER] = Value::from(name.as_str());
            ActiveStatus::Set
        }
    };

    let mut history_added = 0;
    let known = state["history"].as_array().cloned().unwrap_or_default();
    if let Some(history) = state["history"].as_array_mut() {
        for entry in source_state["history"].as_array().into_iter().flatten() {
            let marked = marked_as_migrated(entry);
            if !known.contains(&marked) {
                history.push(marked);
                history_added += 1;
            }
        }
    }
    if !dry_run && (active_status == ActiveStatus::Set || history_added > 0) {
        target.save_state(state)?;
    }
    Ok(MovedState {
        active,
        active_status,
        history_added,
    })
}

fn marked_as_migrated(entry: &Value) -> Value {
    let mut fields: Map<String, Value> = entry.as_object().cloned().unwrap_or_default();
    fields.insert("from".to_owned(), Value::from(ORIGIN));
    Value::Object(fields)
}
