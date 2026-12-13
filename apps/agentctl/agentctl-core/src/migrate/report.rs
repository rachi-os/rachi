//! What a migration did (or, under `--dry-run`, would do). Holds names and
//! counts only: no login and no key.

use serde_json::{Value, json};

/// What happened to one account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountStatus {
    /// Sealed into the store (or would be, in a dry run).
    Migrated,
    /// Already there with the same login.
    Unchanged,
    /// Already there with a different login; left as it is.
    Conflict,
}

impl AccountStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            AccountStatus::Migrated => "migrated",
            AccountStatus::Unchanged => "unchanged",
            AccountStatus::Conflict => "conflict",
        }
    }
}

/// What happened to the master key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStatus {
    /// Put into the key source.
    Stored,
    /// The key source already had this key.
    Same,
}

impl KeyStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            KeyStatus::Stored => "stored",
            KeyStatus::Same => "same",
        }
    }
}

/// What happened to the active account of ccswitch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveStatus {
    /// ccswitch had no active account.
    None,
    /// Now the active account of `claude-code`.
    Set,
    /// agentctl already named it.
    Unchanged,
    /// agentctl names another one; kept, or the account is in conflict.
    Kept,
}

impl ActiveStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ActiveStatus::None => "none",
            ActiveStatus::Set => "set",
            ActiveStatus::Unchanged => "unchanged",
            ActiveStatus::Kept => "kept",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationReport {
    pub dry_run: bool,
    pub key: KeyStatus,
    pub accounts: Vec<(String, AccountStatus)>,
    pub active: Option<String>,
    pub active_status: ActiveStatus,
    pub history_added: usize,
}

impl MigrationReport {
    pub fn count(&self, status: AccountStatus) -> usize {
        self.accounts
            .iter()
            .filter(|(_, account)| *account == status)
            .count()
    }

    /// Whether any account is in conflict (the command then exits with 4).
    pub fn has_conflicts(&self) -> bool {
        self.count(AccountStatus::Conflict) > 0
    }

    pub fn to_value(&self) -> Value {
        let accounts: Vec<Value> = self
            .accounts
            .iter()
            .map(|(name, status)| json!({"name": name, "status": status.as_str()}))
            .collect();
        json!({
            "dry_run": self.dry_run,
            "key": self.key.as_str(),
            "accounts": accounts,
            "active": {"name": self.active, "status": self.active_status.as_str()},
            "history_added": self.history_added,
        })
    }

    pub fn to_text(&self) -> String {
        let mut lines = vec![format!(
            "{}key: {}",
            if self.dry_run {
                "dry run, nothing written\n"
            } else {
                ""
            },
            self.key.as_str()
        )];
        lines.extend(
            self.accounts
                .iter()
                .map(|(name, status)| format!("{name}: {}", status.as_str())),
        );
        lines.push(format!(
            "active: {} ({})",
            self.active.as_deref().unwrap_or("-"),
            self.active_status.as_str()
        ));
        lines.push(format!("history entries added: {}", self.history_added));
        lines.join("\n")
    }
}
