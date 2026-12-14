//! A check that gets no answer ends after the patience, and the verifier then says it is not usable.

use std::process::Command;
use std::time::{Duration, Instant};

use rachi_auth::Verifier;

fn shell(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", script]);
    command
}

#[test]
fn a_child_that_never_answers_ends_the_check_after_the_patience() {
    let mut verifier = Verifier::spawn(shell("sleep 30")).unwrap();
    verifier.set_patience(Some(Duration::from_millis(200)));
    let started = Instant::now();
    assert!(!verifier.check(b"x"));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(
        !verifier.is_usable(),
        "the stream is out of step after a timeout"
    );
}

#[test]
fn a_child_that_answered_stays_usable_and_a_dead_one_is_not() {
    let answer_yes = "while head -c 5 >/dev/null; do printf '\\000\\000\\000\\001\\001' >&0; done";
    let mut verifier = Verifier::spawn(shell(answer_yes)).unwrap();
    verifier.set_patience(Some(Duration::from_secs(5)));
    assert!(verifier.check(b"x"));
    assert!(verifier.is_usable());
    assert!(verifier.check(b"y"));

    let mut dead = Verifier::spawn(shell("exit 0")).unwrap();
    while dead.is_usable() {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!dead.check(b"x"));
}
