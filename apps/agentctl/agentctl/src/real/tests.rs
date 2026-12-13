//! The real seams against fake programs in a temporary `PATH`: nothing of the machine's is run.

use std::fs;
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use agentctl_providers::claude_code::renew::Renewer;
use agentctl_providers::claude_code::service::{Ask, Followup, Notifier, PlanRunner, Urgency};
use agentctl_providers::claude_code::sessions::Step;
use tempfile::TempDir;

use super::{ClaudeRenewer, NotifySend, ProcessRunner};
use crate::daemon::tests::script_in;

/// The fake programs' folder first, then the system's (the scripts use `sleep`, `touch`).
fn path_with_system(sandbox: &TempDir) -> String {
    format!("{}:/usr/bin:/bin", sandbox.path().display())
}

fn run_step(argv: &[&str], cwd: &str) -> Step {
    Step::Run {
        argv: argv.iter().map(ToString::to_string).collect(),
        cwd: cwd.to_string(),
    }
}

fn wait_for_file(path: &std::path::Path) -> String {
    let started = Instant::now();
    loop {
        if let Ok(text) = fs::read_to_string(path)
            && !text.is_empty()
        {
            return text;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "no {path:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_run_step_starts_the_program_found_on_the_path_in_its_folder() {
    let sandbox = TempDir::new().unwrap();
    let work = sandbox.path().join("work");
    fs::create_dir_all(&work).unwrap();
    script_in(
        sandbox.path(),
        "claude",
        r#"echo "$PWD|$*" > "${0%/*}/ran""#,
    );
    let runner = ProcessRunner::new(&path_with_system(&sandbox));
    runner
        .run(&[run_step(
            &["claude", "--bg", "--resume", "s1", "carry on; echo hacked"],
            &work.display().to_string(),
        )])
        .expect("the plan runs");
    let line = fs::read_to_string(sandbox.path().join("ran")).unwrap();
    assert_eq!(
        line.trim(),
        format!("{}|--bg --resume s1 carry on; echo hacked", work.display())
    );
}

#[test]
fn a_failing_step_stops_the_plan() {
    let sandbox = TempDir::new().unwrap();
    script_in(sandbox.path(), "fails", "exit 3");
    script_in(sandbox.path(), "after", r#"touch "${0%/*}/after-ran""#);
    let runner = ProcessRunner::new(&path_with_system(&sandbox));
    let error = runner
        .run(&[run_step(&["fails"], ""), run_step(&["after"], "")])
        .expect_err("the first step fails");
    assert_eq!(error.id(), "daemon.step_failed");
    assert!(!sandbox.path().join("after-ran").exists());

    let missing = runner
        .run(&[run_step(&["nothing-like-it"], "")])
        .expect_err("not on the path");
    assert_eq!(missing.id(), "daemon.step_failed");
    let empty = runner.run(&[run_step(&[], "")]).expect_err("empty");
    assert_eq!(empty.id(), "daemon.step_failed");
}

#[test]
fn spawn_returns_at_once_and_focus_is_not_supported_yet() {
    let sandbox = TempDir::new().unwrap();
    script_in(
        sandbox.path(),
        "terminal",
        r#"sleep 0.2; echo "$*" > "${0%/*}/spawned""#,
    );
    let runner = ProcessRunner::new(&path_with_system(&sandbox));
    let started = Instant::now();
    runner
        .run(&[Step::Spawn {
            argv: vec!["terminal".into(), "--dir=/x".into()],
            cwd: String::new(),
        }])
        .unwrap();
    assert!(started.elapsed() < Duration::from_millis(150));
    assert_eq!(
        wait_for_file(&sandbox.path().join("spawned")).trim(),
        "--dir=/x"
    );

    let focus = runner
        .run(&[Step::FocusWindow {
            address: "0x1".into(),
        }])
        .expect_err("no compositor yet");
    assert_eq!(focus.id(), "module.unsupported");
}

#[test]
fn terminate_and_wait_exit_follow_a_process() {
    let runner = ProcessRunner::new("").with_patience(Duration::from_millis(300));
    let mut child = Command::new("sleep").arg("30").spawn().unwrap();
    let pid = child.id();

    let waited = runner.run(&[Step::WaitExit { pid }]);
    assert_eq!(waited.expect_err("still alive").id(), "daemon.step_failed");

    runner.run(&[Step::Terminate { pid }]).unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success());
    // Reaped: nothing is left of it.
    runner.run(&[Step::WaitExit { pid }]).unwrap();
}

#[test]
fn the_renewer_runs_claude_auth_status_in_the_given_config_dir() {
    let sandbox = TempDir::new().unwrap();
    let config = sandbox.path().join("config");
    fs::create_dir_all(&config).unwrap();
    script_in(
        sandbox.path(),
        "claude",
        r#"echo "$CLAUDE_CONFIG_DIR|$*" > "$CLAUDE_CONFIG_DIR/seen"; exit 1"#,
    );
    let renewer = ClaudeRenewer::new("claude", &sandbox.path().display().to_string());
    assert_eq!(renewer.run(&config), "");
    assert_eq!(
        fs::read_to_string(config.join("seen")).unwrap().trim(),
        format!("{}|auth status --json", config.display())
    );
}

#[test]
fn the_renewer_gives_up_on_a_hung_or_missing_claude() {
    let sandbox = TempDir::new().unwrap();
    let path = sandbox.path().display().to_string();
    assert!(
        ClaudeRenewer::new("claude", &path)
            .run(sandbox.path())
            .contains("not found")
    );
    script_in(sandbox.path(), "claude", "exec sleep 30");
    let path = path_with_system(&sandbox);
    let started = Instant::now();
    let text = ClaudeRenewer::new("claude", &path)
        .with_timeout(Duration::from_millis(200))
        .run(sandbox.path());
    assert!(text.starts_with("timed out"), "{text}");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_button_press_comes_back_as_a_follow_up() {
    let sandbox = TempDir::new().unwrap();
    script_in(
        sandbox.path(),
        "notify-send",
        r#"echo "$*" >> "${0%/*}/calls"; echo continue"#,
    );
    let (sender, receiver) = mpsc::channel();
    let notifier = NotifySend::new(&path_with_system(&sandbox), sender);
    notifier.ask(Ask {
        title: "Claude: a session hit the limit".into(),
        body: "restart it?".into(),
        actions: vec![("continue".into(), "Continue".into())],
        followup: Followup::Continue("s1".into()),
    });
    let pressed = receiver.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(pressed.followup, Followup::Continue("s1".into()));
    assert_eq!(pressed.choice, "continue");
    let calls = fs::read_to_string(sandbox.path().join("calls")).unwrap();
    assert!(
        calls.contains("--wait --action=continue=Continue"),
        "{calls}"
    );
}

#[test]
fn a_notify_send_without_buttons_shows_the_text_alone() {
    let sandbox = TempDir::new().unwrap();
    script_in(
        sandbox.path(),
        "notify-send",
        r#"echo "$*" >> "${0%/*}/calls"
case "$*" in *--action*) exit 1;; esac"#,
    );
    let (sender, receiver) = mpsc::channel();
    let notifier = NotifySend::new(&path_with_system(&sandbox), sender);
    notifier.ask(Ask {
        title: "T".into(),
        body: "B".into(),
        actions: vec![("continue".into(), "Continue".into())],
        followup: Followup::SignIn,
    });
    notifier.send("Claude: account switched", "alice to bob", Urgency::Normal);
    let started = Instant::now();
    let calls = loop {
        let calls = fs::read_to_string(sandbox.path().join("calls")).unwrap_or_default();
        if calls.lines().count() >= 3 || started.elapsed() > Duration::from_secs(10) {
            break calls;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(calls.lines().count(), 3, "{calls}");
    assert!(calls.contains("-u normal Claude: account switched alice to bob"));
    assert!(receiver.try_recv().is_err());
}
