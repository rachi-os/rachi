//! The status as text for a person. `--json` prints the status itself.

use agentctl_providers::claude_code::service::{AccountStatus, Status};

/// One line per fact: the lock, the policy, then every account with its limits.
pub fn status_text(status: &Status) -> String {
    let mut lines = Vec::new();
    if !status.initialized {
        lines.push("not initialized: no account is saved yet".to_string());
    }
    if let Some(unknown) = &status.unknown_login {
        lines.push(format!(
            "signed in with a login that is not saved: {unknown}"
        ));
    }
    for account in &status.accounts {
        lines.extend(account_lines(account));
    }
    if status.accounts.is_empty() {
        lines.push("no accounts".to_string());
    }
    lines.join("\n")
}

/// `* name  email  plan` for the active one, `o` for the others, `x` for a turned-off one.
pub fn account_line(account: &AccountStatus) -> String {
    let mark = if account.disabled {
        'x'
    } else if account.active {
        '*'
    } else {
        'o'
    };
    format!(
        "{mark} {}  {}  {}",
        account.name, account.email, account.plan
    )
    .trim_end()
    .to_string()
}

fn account_lines(account: &AccountStatus) -> Vec<String> {
    let mut lines = vec![account_line(account)];
    for limit in &account.limits {
        lines.push(format!(
            "    {}: {:.0}% used{}",
            limit.label,
            limit.used * 100.0,
            if limit.aged { " (reset passed)" } else { "" }
        ));
    }
    if let Some(expired) = &account.login_expired {
        lines.push(format!("    sign-in expired: {}", expired.reason));
    }
    if !account.usage_status.is_empty() {
        lines.push(format!("    ! {}", account.usage_status));
    }
    lines
}
