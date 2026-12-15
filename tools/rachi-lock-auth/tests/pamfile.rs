//! Lint of the text of the PAM service of the lock (always runs; no PAM involved).
//!
//! The stack is also run on a small model of Linux-PAM's rules (`pam.conf(5)`, `pam(8)`), against
//! every answer its modules can give, to prove what the jumps do: a wrong password never falls
//! through to success, and the jumps land on the right module.

use std::fs;
use std::path::PathBuf;

/// One line of the file: type, control (`[...]` kept whole), module, arguments.
struct Row {
    kind: String,
    optional_module: bool,
    control: String,
    module: String,
    arguments: Vec<String>,
}

fn rows() -> Vec<Row> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../distributions/arch/packaging/lock/rachi-lock");
    fs::read_to_string(path)
        .expect("the pam file of the lock")
        .lines()
        .filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty())
        .map(parse_row)
        .collect()
}

fn parse_row(line: &str) -> Row {
    let (kind, rest) = line.trim().split_once(char::is_whitespace).unwrap();
    let rest = rest.trim_start();
    let (control, rest) = if rest.starts_with('[') {
        let end = rest.find(']').expect("a closed bracket") + 1;
        rest.split_at(end)
    } else {
        rest.split_once(char::is_whitespace).unwrap()
    };
    let mut words = rest.split_whitespace();
    Row {
        kind: kind.trim_start_matches('-').to_owned(),
        optional_module: kind.starts_with('-'),
        control: control.to_owned(),
        module: words.next().unwrap().to_owned(),
        arguments: words.map(str::to_owned).collect(),
    }
}

fn auth_rows() -> Vec<Row> {
    rows()
        .into_iter()
        .filter(|row| row.kind == "auth")
        .collect()
}

fn index_of(rows: &[Row], module: &str) -> usize {
    rows.iter()
        .position(|row| row.module == module)
        .unwrap_or_else(|| panic!("no line of {module}"))
}

#[test]
fn there_is_no_faillock_line_the_ladder_is_the_locks_own() {
    for row in rows() {
        assert!(
            !row.module.contains("faillock"),
            "pam_faillock has one threshold and a tally shared with sudo and login: {}",
            row.module
        );
    }
}

#[test]
fn a_failed_answer_is_delayed_before_the_stack_runs() {
    let rows = auth_rows();
    let delay = index_of(&rows, "pam_faildelay.so");
    assert!(delay < index_of(&rows, "pam_unix.so"));
    assert!(rows[delay].arguments.contains(&"delay=3000000".to_owned()));
    assert_eq!(rows[delay].control, "optional");
}

#[test]
fn the_account_stack_is_the_one_of_system_auth() {
    let account: Vec<Row> = rows()
        .into_iter()
        .filter(|row| row.kind == "account")
        .collect();
    assert_eq!(account.len(), 1);
    assert_eq!(account[0].control, "include");
    assert_eq!(account[0].module, "system-auth");
    assert!(
        !auth_rows()
            .iter()
            .any(|row| row.module == "system-auth" || row.control == "include"),
        "the auth stack must not include system-auth: it would count a second time"
    );
}

/// What a module can answer, the part of `pam_*` return codes that the controls here name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reply {
    Success,
    AuthErr,
    UserUnknown,
    AuthinfoUnavail,
    MaxTries,
    ServiceErr,
    Ignore,
}

const ALL_REPLIES: [Reply; 7] = [
    Reply::Success,
    Reply::AuthErr,
    Reply::UserUnknown,
    Reply::AuthinfoUnavail,
    Reply::MaxTries,
    Reply::ServiceErr,
    Reply::Ignore,
];

impl Reply {
    fn name(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::AuthErr => "auth_err",
            Self::UserUnknown => "user_unknown",
            Self::AuthinfoUnavail => "authinfo_unavail",
            Self::MaxTries => "maxtries",
            Self::ServiceErr => "service_err",
            Self::Ignore => "ignore",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Ignore,
    Ok,
    Done,
    Bad,
    Die,
    Reset,
    Jump(usize),
}

/// The action a control gives to a reply (`pam.conf(5)`: the four keywords are shorthands).
fn action_of(control: &str, reply: Reply) -> Action {
    let good = reply == Reply::Success;
    match control {
        "required" => {
            if good {
                Action::Ok
            } else {
                Action::Bad
            }
        }
        "requisite" => {
            if good {
                Action::Ok
            } else {
                Action::Die
            }
        }
        "sufficient" => {
            if good {
                Action::Done
            } else {
                Action::Ignore
            }
        }
        "optional" => {
            if good {
                Action::Ok
            } else {
                Action::Ignore
            }
        }
        bracket => {
            let inner = bracket.trim_start_matches('[').trim_end_matches(']');
            let mut default = None;
            for pair in inner.split_whitespace() {
                let (value, action) = pair.split_once('=').expect("value=action");
                let action = match action {
                    "ignore" => Action::Ignore,
                    "ok" => Action::Ok,
                    "done" => Action::Done,
                    "bad" => Action::Bad,
                    "die" => Action::Die,
                    "reset" => Action::Reset,
                    count => Action::Jump(count.parse().expect("a jump count")),
                };
                if value == reply.name() {
                    return action;
                }
                if value == "default" {
                    default = Some(action);
                }
            }
            default.expect("every reply is covered by a default")
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Nothing,
    Good,
    Failed,
}

/// Runs the rows with the replies of `answer(module)`; `true` when the stack succeeds. A stack
/// that no module spoke for fails (PAM_MUST_FAIL_CODE).
fn passes(rows: &[Row], answer: &dyn Fn(&str) -> Reply) -> bool {
    let mut status = Status::Nothing;
    let mut index = 0;
    while index < rows.len() {
        let row = &rows[index];
        index += 1;
        let action = action_of(&row.control, answer(&row.module));
        let mut jump = 0;
        match action {
            Action::Ignore => {}
            Action::Ok | Action::Jump(_) => {
                if status != Status::Failed {
                    status = Status::Good;
                }
                if let Action::Jump(count) = action {
                    jump = count;
                }
            }
            Action::Done => {
                if status != Status::Failed {
                    status = Status::Good;
                }
                break;
            }
            Action::Bad => status = Status::Failed,
            Action::Die => {
                status = Status::Failed;
                break;
            }
            Action::Reset => status = Status::Nothing,
        }
        index += jump;
    }
    status == Status::Good
}

fn model(rows: &[Row], systemd_home: Reply, unix: Reply, delay: Reply) -> bool {
    passes(rows, &|module| match module {
        "pam_systemd_home.so" => systemd_home,
        "pam_unix.so" => unix,
        "pam_faildelay.so" => delay,
        "pam_deny.so" => Reply::AuthErr,
        "pam_permit.so" => Reply::Success,
        other => panic!("the model does not know {other}"),
    })
}

#[test]
fn a_wrong_password_can_never_fall_through_to_success() {
    let rows = auth_rows();
    for systemd_home in ALL_REPLIES {
        for unix in ALL_REPLIES {
            for delay in [Reply::Ignore, Reply::Success, Reply::AuthErr] {
                let passed = model(&rows, systemd_home, unix, delay);
                let someone_said_yes = systemd_home == Reply::Success || unix == Reply::Success;
                assert!(
                    !passed || someone_said_yes,
                    "success with home={systemd_home:?} unix={unix:?} delay={delay:?}"
                );
            }
        }
    }
}

#[test]
fn a_right_password_gets_through_whatever_the_other_modules_say() {
    let rows = auth_rows();
    for systemd_home in [Reply::UserUnknown, Reply::AuthinfoUnavail, Reply::Ignore] {
        for delay in [Reply::Ignore, Reply::Success, Reply::AuthErr] {
            assert!(model(&rows, systemd_home, Reply::Success, delay));
        }
    }
    assert!(
        model(&rows, Reply::Success, Reply::AuthErr, Reply::Ignore),
        "a homed user"
    );
}

#[test]
fn a_wrong_password_ends_the_stack_at_pam_unix() {
    let rows = auth_rows();
    let unix = index_of(&rows, "pam_unix.so");
    for reply in ALL_REPLIES
        .into_iter()
        .filter(|reply| *reply != Reply::Success)
    {
        assert_eq!(
            action_of(&rows[unix].control, reply),
            Action::Die,
            "{reply:?}"
        );
    }
}

#[test]
fn every_jump_lands_on_pam_permit_and_none_on_pam_deny_or_past_the_end() {
    let rows = auth_rows();
    let permit = index_of(&rows, "pam_permit.so");
    assert_eq!(permit, rows.len() - 1, "pam_permit is the last line");
    assert!(index_of(&rows, "pam_deny.so") < permit);
    let mut jumps = 0;
    for (position, row) in rows.iter().enumerate() {
        for reply in ALL_REPLIES {
            if let Action::Jump(count) = action_of(&row.control, reply) {
                jumps += 1;
                assert_eq!(
                    position + 1 + count,
                    permit,
                    "{} jumps {count} on {reply:?} and misses pam_permit",
                    row.module
                );
            }
        }
    }
    assert_eq!(
        jumps, 2,
        "pam_systemd_home and pam_unix on success, nothing else"
    );
}

#[test]
fn the_missing_homed_module_is_skipped_not_fatal() {
    let rows = auth_rows();
    let homed = &rows[index_of(&rows, "pam_systemd_home.so")];
    assert!(
        homed.optional_module,
        "a leading dash: a machine without it still works"
    );
}
