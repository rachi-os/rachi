//! Lint of the text of the PAM service of the lock (always runs; no PAM involved).

use std::fs;
use std::path::PathBuf;

const PROPOSED_VALUES: &str = "deny=5 unlock_time=600";

fn lines() -> Vec<Vec<String>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../distributions/arch/packaging/lock/rachi-lock");
    fs::read_to_string(path)
        .expect("the pam file of the lock")
        .lines()
        .filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty())
        .map(|line| line.split_whitespace().map(str::to_string).collect())
        .collect()
}

fn position(rows: &[Vec<String>], kind: &str, module_and_word: &[&str]) -> usize {
    rows.iter()
        .position(|row| {
            row[0].trim_start_matches('-') == kind
                && module_and_word
                    .iter()
                    .all(|word| row.iter().any(|field| field == word))
        })
        .unwrap_or_else(|| panic!("no {kind} line with {module_and_word:?}"))
}

fn text_of(rows: &[Vec<String>], index: usize) -> String {
    rows[index].join(" ")
}

#[test]
fn faillock_checks_before_the_stack_and_counts_after_it() {
    let rows = lines();
    let preauth = position(&rows, "auth", &["pam_faillock.so", "preauth"]);
    let stack = position(&rows, "auth", &["pam_unix.so"]);
    let authfail = position(&rows, "auth", &["pam_faillock.so", "authfail"]);
    assert!(preauth < stack, "preauth must come before pam_unix");
    assert!(stack < authfail, "authfail must come after pam_unix");
}

#[test]
fn both_faillock_lines_carry_the_proposed_limits() {
    let rows = lines();
    for word in ["preauth", "authfail"] {
        let row = text_of(&rows, position(&rows, "auth", &["pam_faillock.so", word]));
        assert!(
            row.contains(PROPOSED_VALUES),
            "{word} line lacks {PROPOSED_VALUES}: {row}"
        );
    }
}

#[test]
fn a_failed_answer_is_delayed() {
    let rows = lines();
    let delay = position(&rows, "auth", &["pam_faildelay.so"]);
    assert!(delay < position(&rows, "auth", &["pam_unix.so"]));
    assert!(text_of(&rows, delay).contains("delay="));
}

#[test]
fn the_account_stack_is_the_one_of_system_auth() {
    let rows = lines();
    let account = position(&rows, "account", &["include", "system-auth"]);
    assert!(text_of(&rows, account).starts_with("account"));
    assert!(
        !rows
            .iter()
            .any(|row| row[0] == "auth" && row.iter().any(|field| field == "system-auth")),
        "the auth stack must not include system-auth: its own faillock would count twice"
    );
}
