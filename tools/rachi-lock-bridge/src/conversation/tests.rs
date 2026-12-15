use std::collections::VecDeque;

use super::*;
use crate::fakes::{Child, Disk, RIGHT, TestClock};

enum Step {
    Say(String),
    /// Time passes (seconds) and the wait of the loop ends.
    Wait(u64),
    Close,
}

struct Script {
    steps: VecDeque<Step>,
    clock: TestClock,
    waits: Vec<Option<Duration>>,
}

impl Source for Script {
    fn next(&mut self, wait: Option<Duration>) -> Event {
        self.waits.push(wait);
        match self.steps.pop_front() {
            Some(Step::Say(line)) => Event::Line(line),
            Some(Step::Wait(seconds)) => {
                self.clock.advance_secs(seconds);
                Event::Waited
            }
            Some(Step::Close) | None => Event::Closed,
        }
    }
}

fn say(line: &str) -> Step {
    Step::Say(line.to_owned())
}

fn check(password: &[u8]) -> Step {
    say(&format!("check {}", String::from_utf8_lossy(password)))
}

fn run(
    clock: &TestClock,
    disk: &Disk,
    steps: Vec<Step>,
) -> (Vec<String>, bool, Vec<Option<Duration>>) {
    let mut guard = Guard::open(clock.clone(), disk.clone(), Child::on(disk));
    let mut script = Script {
        steps: steps.into(),
        clock: clock.clone(),
        waits: Vec::new(),
    };
    let mut output = Vec::new();
    let unlocked = converse(&mut script, &mut output, &mut guard, |_| {});
    let lines = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    (lines, unlocked, script.waits)
}

#[test]
fn a_wrong_password_is_denied_and_the_third_brings_a_pause() {
    let (clock, disk) = (TestClock::at(10), Disk::default());
    let (lines, unlocked, _) = run(
        &clock,
        &disk,
        vec![
            check(b"a"),
            check(b"b"),
            check(b"c"),
            check(RIGHT),
            Step::Close,
        ],
    );
    assert_eq!(
        lines,
        ["denied", "denied", "denied", "paused 300", "paused 300"],
        "a check during the pause gets paused, never denied or granted"
    );
    assert!(!unlocked);
}

#[test]
fn the_end_of_the_pause_is_told_the_moment_it_comes() {
    let (clock, disk) = (TestClock::at(10), Disk::default());
    let mut steps = vec![check(b"a"), check(b"b"), check(b"c")];
    steps.extend([Step::Wait(299), Step::Wait(1), check(RIGHT)]);
    steps.push(say("unlocked"));
    let (lines, unlocked, waits) = run(&clock, &disk, steps);
    assert_eq!(
        lines,
        [
            "denied",
            "denied",
            "denied",
            "paused 300",
            "resumed",
            "granted"
        ]
    );
    assert!(unlocked);
    assert_eq!(waits[0], None, "no pause, wait for ever");
    assert_eq!(
        waits[3],
        Some(LOOK_AGAIN),
        "a running pause is looked at every second"
    );
}

#[test]
fn a_restart_into_a_running_pause_tells_it_first_and_then_its_end() {
    let (clock, disk) = (TestClock::at(10), Disk::default());
    run(
        &clock,
        &disk,
        vec![check(b"a"), check(b"b"), check(b"c"), Step::Close],
    );
    clock.advance_secs(100);
    let (lines, _, _) = run(&clock, &disk, vec![Step::Wait(200), Step::Close]);
    assert_eq!(lines, ["paused 200", "resumed"]);
}

#[test]
fn a_clean_start_says_nothing() {
    let (clock, disk) = (TestClock::at(10), Disk::default());
    let (lines, unlocked, _) = run(
        &clock,
        &disk,
        vec![say("locked"), say("nonsense"), Step::Close],
    );
    assert!(lines.is_empty());
    assert!(!unlocked);
}

#[test]
fn an_unknown_line_is_never_a_grant() {
    let (clock, disk) = (TestClock::at(10), Disk::default());
    let (lines, _, _) = run(
        &clock,
        &disk,
        vec![
            say("grant"),
            say("granted"),
            say("check"),
            say("check "),
            Step::Close,
        ],
    );
    assert_eq!(
        lines,
        ["denied"],
        "only the empty check is asked, and it is wrong"
    );
    assert_eq!(disk.content(), None, "the empty check was counted");
}

#[test]
fn the_lines_carry_no_count_and_no_password() {
    let (clock, disk) = (TestClock::at(10), Disk::default());
    let (lines, _, _) = run(
        &clock,
        &disk,
        vec![
            check(b"hunter2"),
            check(b"hunter2"),
            check(b"hunter2"),
            Step::Close,
        ],
    );
    assert!(lines.iter().all(|line| !line.contains("hunter2")));
    assert!(lines.iter().all(|line| Answer::parse(line).is_some()));
}
