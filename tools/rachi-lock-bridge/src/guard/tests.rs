use std::time::Duration;

use super::*;
use crate::fakes::{Child, Disk, RIGHT, TestClock};

type Test = Guard<TestClock, Disk, Child>;

fn guard(clock: &TestClock, disk: &Disk) -> Test {
    Guard::open(clock.clone(), disk.clone(), Child::on(disk))
}

fn secs(count: u64) -> Duration {
    Duration::from_secs(count)
}

fn wrong(guard: &mut Test) -> Outcome {
    guard.attempt(b"wrong")
}

#[test]
fn three_wrong_passwords_close_the_input_for_five_minutes() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut guard = guard(&clock, &disk);
    assert_eq!(wrong(&mut guard), Outcome::Denied { pause: None });
    assert_eq!(wrong(&mut guard), Outcome::Denied { pause: None });
    assert_eq!(
        wrong(&mut guard),
        Outcome::Denied {
            pause: Some(secs(300))
        }
    );
    assert_eq!(guard.pause_left(), Some(secs(300)));
}

#[test]
fn the_whole_ladder_runs_and_the_wall_of_pauses_matches_the_table() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut guard = guard(&clock, &disk);
    let mut pauses = Vec::new();
    for _ in 0..11 {
        let Outcome::Denied { pause } = wrong(&mut guard) else {
            panic!("a refusal where the pause was over")
        };
        pauses.push(pause.map(|pause| pause.as_secs()));
        if let Some(pause) = pause {
            clock.advance(pause);
        }
    }
    assert_eq!(
        pauses,
        [
            None,
            None,
            Some(300),
            None,
            Some(900),
            None,
            Some(1200),
            None,
            Some(1200),
            None,
            Some(1200)
        ]
    );
}

#[test]
fn a_right_password_resets_at_every_step() {
    for before in 0..=9u32 {
        let (clock, disk) = (TestClock::at(100), Disk::default());
        let mut guard = guard(&clock, &disk);
        for _ in 0..before {
            if let Outcome::Denied { pause: Some(pause) } = wrong(&mut guard) {
                clock.advance(pause);
            }
        }
        assert_eq!(guard.attempt(RIGHT), Outcome::Granted, "after {before}");
        assert_eq!(guard.pause_left(), None);
        assert_eq!(wrong(&mut guard), Outcome::Denied { pause: None });
        assert_eq!(wrong(&mut guard), Outcome::Denied { pause: None });
        assert_eq!(
            wrong(&mut guard),
            Outcome::Denied {
                pause: Some(secs(300))
            },
            "the count started again after {before}"
        );
    }
}

fn paused_guard(clock: &TestClock, disk: &Disk) -> Test {
    let mut guard = guard(clock, disk);
    for _ in 0..3 {
        wrong(&mut guard);
    }
    guard
}

#[test]
fn the_boundary_of_a_pause_is_one_second_before_exact_and_after() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut guard = paused_guard(&clock, &disk);
    clock.advance_secs(299);
    assert_eq!(
        guard.attempt(RIGHT),
        Outcome::Refused { left: secs(1) },
        "one second before the end even the right password waits"
    );
    clock.advance_secs(1);
    assert_eq!(guard.pause_left(), None, "the exact end is open");
    assert_eq!(guard.attempt(RIGHT), Outcome::Granted);
}

#[test]
fn after_a_pause_the_count_goes_on_where_it_was() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut guard = paused_guard(&clock, &disk);
    clock.advance_secs(301);
    assert_eq!(
        wrong(&mut guard),
        Outcome::Denied { pause: None },
        "the 4th"
    );
    assert_eq!(
        wrong(&mut guard),
        Outcome::Denied {
            pause: Some(secs(900))
        },
        "the 5th: 2 more after the first pause"
    );
}

#[test]
fn attempts_during_a_pause_neither_reach_the_child_nor_count() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut guard = paused_guard(&clock, &disk);
    let asked_before = guard.checker.asked.get();
    let on_disk = disk.content();
    for _ in 0..20 {
        clock.advance_secs(10);
        assert!(matches!(guard.attempt(b"wrong"), Outcome::Refused { .. }));
        assert!(matches!(guard.attempt(RIGHT), Outcome::Refused { .. }));
    }
    assert_eq!(guard.checker.asked.get(), asked_before);
    assert_eq!(disk.content(), on_disk, "not even written");
    clock.advance_secs(101);
    assert_eq!(
        wrong(&mut guard),
        Outcome::Denied { pause: None },
        "the 4th, not the 44th"
    );
}

#[test]
fn a_restart_during_a_pause_keeps_the_pause_and_the_count() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    drop(paused_guard(&clock, &disk));
    clock.advance_secs(100);
    let mut restarted = guard(&clock, &disk);
    assert_eq!(restarted.pause_left(), Some(secs(200)));
    assert!(matches!(restarted.attempt(RIGHT), Outcome::Refused { .. }));
    clock.advance_secs(200);
    assert_eq!(wrong(&mut restarted), Outcome::Denied { pause: None });
    assert_eq!(
        wrong(&mut restarted),
        Outcome::Denied {
            pause: Some(secs(900))
        },
        "the count of 3 was kept over the restart"
    );
}

#[test]
fn a_restart_between_wrong_passwords_keeps_the_count() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut first = guard(&clock, &disk);
    wrong(&mut first);
    wrong(&mut first);
    drop(first);
    let mut second = guard(&clock, &disk);
    assert_eq!(
        wrong(&mut second),
        Outcome::Denied {
            pause: Some(secs(300))
        }
    );
}

#[test]
fn the_attempt_is_written_before_the_child_sees_the_password() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut guard = guard(&clock, &disk);
    guard.attempt(RIGHT);
    let seen = guard.checker.disk_when_asked.borrow().clone();
    assert_eq!(
        seen,
        [Some(b"{\"version\":1,\"wrong\":1}\n".to_vec())],
        "one wrong attempt was on the disk when the child was asked"
    );
    assert_eq!(
        disk.content(),
        Some(b"{\"version\":1,\"wrong\":0}\n".to_vec()),
        "and the right answer cleared it"
    );
}

#[test]
fn a_bridge_killed_between_the_write_and_the_answer_counts_the_attempt() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut first = guard(&clock, &disk);
    wrong(&mut first);
    wrong(&mut first);
    let dying = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        struct Gone;
        impl Checker for Gone {
            fn ready(&mut self) -> bool {
                true
            }
            fn ask(&mut self, _: &[u8]) -> bool {
                panic!("killed while the child is asked")
            }
        }
        let mut guard = Guard::open(clock.clone(), disk.clone(), Gone);
        guard.attempt(RIGHT)
    }));
    assert!(dying.is_err());
    let restarted = guard(&clock, &disk);
    assert_eq!(
        restarted.pause_left(),
        Some(secs(300)),
        "the third was counted"
    );
}

#[test]
fn a_child_that_dies_while_checking_is_a_wrong_attempt() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut guard = guard(&clock, &disk);
    guard.checker.dies_on_the_way.set(true);
    for _ in 0..2 {
        assert_eq!(guard.attempt(RIGHT), Outcome::Denied { pause: None });
    }
    assert_eq!(
        guard.attempt(RIGHT),
        Outcome::Denied {
            pause: Some(secs(300))
        }
    );
}

#[test]
fn a_child_that_could_not_start_never_saw_the_password_and_costs_nothing() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut guard = guard(&clock, &disk);
    guard.checker.startable.set(false);
    for _ in 0..10 {
        assert_eq!(guard.attempt(RIGHT), Outcome::Denied { pause: None });
    }
    assert_eq!(guard.checker.asked.get(), 0);
    assert_eq!(disk.content(), None);
    assert_eq!(guard.pause_left(), None);
}

#[test]
fn the_wall_clock_is_not_part_of_it() {
    // The guard reads only its Clock, which in the program is CLOCK_BOOTTIME; the test clock is the
    // only time there is, so no other source can move a pause.
    let source = include_str!("../clock.rs");
    assert!(source.contains("ClockId::Boottime"));
    assert!(!source.contains("SystemTime"));
    assert!(!source.contains("Realtime"));
    assert!(!include_str!("../guard.rs").contains("SystemTime"));
}

#[test]
fn a_damaged_record_pauses_for_the_first_step_and_is_rewritten() {
    for damaged in [
        &b""[..],
        b"garbage",
        b"{\"version\":9,\"wrong\":1}",
        b"\xff\xfe",
    ] {
        let (clock, disk) = (TestClock::at(100), Disk::holding(damaged));
        let mut guard = guard(&clock, &disk);
        assert_eq!(guard.pause_left(), Some(secs(300)));
        assert!(
            matches!(guard.attempt(RIGHT), Outcome::Refused { .. }),
            "opens nothing"
        );
        let restarted = Guard::open(clock.clone(), disk.clone(), Child::on(&disk));
        assert_eq!(
            restarted.pause_left(),
            Some(secs(300)),
            "the rewritten record keeps it"
        );
        clock.advance_secs(300);
        assert_eq!(
            guard.attempt(RIGHT),
            Outcome::Granted,
            "no lock-out for good"
        );
    }
}

#[test]
fn an_unreadable_record_is_a_damaged_one() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    disk.make_unreadable();
    let guard = guard(&clock, &disk);
    assert_eq!(guard.pause_left(), Some(secs(300)));
}

#[test]
fn a_record_with_an_end_from_another_boot_is_cut_to_the_longest_pause() {
    let clock = TestClock::at(100);
    let disk = Disk::holding(b"{\"version\":1,\"wrong\":3,\"paused_until_ms\":99999999999}");
    let guard = guard(&clock, &disk);
    assert_eq!(guard.pause_left(), Some(secs(1200)));
}

#[test]
fn a_record_that_cannot_be_written_is_counted_in_memory() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    disk.make_read_only();
    let mut guard = guard(&clock, &disk);
    for _ in 0..2 {
        wrong(&mut guard);
    }
    assert_eq!(
        wrong(&mut guard),
        Outcome::Denied {
            pause: Some(secs(300))
        }
    );
    assert!(matches!(guard.attempt(RIGHT), Outcome::Refused { .. }));
    assert_eq!(disk.content(), None);
}

#[test]
fn the_record_on_the_disk_carries_no_password() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut guard = guard(&clock, &disk);
    guard.attempt(b"hunter2-secret");
    let text = String::from_utf8(disk.content().unwrap()).unwrap();
    assert!(!text.contains("hunter2"));
}

/// An Enter in an empty field (owner, 2026-12-15): it is no attempt to guess a password, so it is
/// neither counted nor the start of a pause, and three of them by accident cost nothing.
#[test]
fn an_empty_password_is_not_counted() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let mut guard = guard(&clock, &disk);
    for _ in 0..5 {
        assert_eq!(guard.attempt(b""), Outcome::Denied { pause: None });
    }
    assert_eq!(disk.content(), None, "an empty password wrote a record");
    assert_eq!(wrong(&mut guard), Outcome::Denied { pause: None });
    assert_eq!(guard.attempt(b""), Outcome::Denied { pause: None });
    assert_eq!(wrong(&mut guard), Outcome::Denied { pause: None });
    assert_eq!(
        wrong(&mut guard),
        Outcome::Denied {
            pause: Some(secs(300))
        },
        "the empty one between them broke the row"
    );
}

/// The empty password still goes to the child: for a user without a password (`nullok`) it is the
/// right one. During a pause it is refused like any other.
#[test]
fn an_empty_password_is_asked_and_refused_during_a_pause() {
    let (clock, disk) = (TestClock::at(100), Disk::default());
    let child = Child::on(&disk);
    let asked = child.asked.clone();
    let mut guard = Guard::open(clock.clone(), disk.clone(), child);
    assert_eq!(guard.attempt(b""), Outcome::Denied { pause: None });
    assert_eq!(asked.get(), 1, "the empty password was not asked");
    for _ in 0..3 {
        wrong(&mut guard);
    }
    let before = asked.get();
    assert_eq!(guard.attempt(b""), Outcome::Refused { left: secs(300) });
    assert_eq!(asked.get(), before, "asked during a pause");
}
