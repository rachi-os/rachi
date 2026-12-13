mod support;

use std::rc::Rc;

use rachi_wallpaper::Throttle as ThrottleConfig;
use rachi_wallpaper_net::{PAUSE_AFTER_CONSECUTIVE_429, PAUSE_SECONDS, Throttle};
use support::{FakeClock, cycling_unit, throttle};

fn headers(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| (*value).to_owned())
    }
}

#[test]
fn throttle_longest_host_wins() {
    let clock = Rc::new(FakeClock::default());
    let defaults = Throttle::new(ThrottleConfig::default(), false, clock, cycling_unit());
    assert_eq!(defaults.interval("wallhaven.cc"), 1.5);
    assert_eq!(defaults.interval("w.wallhaven.cc"), 1.0);
    assert_eq!(defaults.interval("www.zastavok.net"), 3.0);
    assert_eq!(defaults.interval("example.org"), 2.0);
    assert_eq!(defaults.interval("notwallhaven.cc"), 2.0);
}

#[test]
fn throttle_waits_the_interval_per_host() {
    let clock = Rc::new(FakeClock::default());
    let mut gate = throttle(
        &clock,
        0.0,
        &[("a.example", 3.0), ("b.example", 1.0)],
        false,
    );
    gate.wait("a.example");
    gate.wait("a.example");
    assert_eq!(*clock.sleeps.borrow(), [3.0]);
    gate.wait("b.example");
    assert_eq!(
        clock.sleeps.borrow().len(),
        1,
        "another host is independent"
    );
}

#[test]
fn throttle_slow_doubles() {
    let clock = Rc::new(FakeClock::default());
    let mut gate = throttle(&clock, 0.2, &[("a.example", 3.0)], true);
    assert_eq!(gate.interval("a.example"), 6.0);
    for _ in 0..40 {
        gate.wait("a.example");
    }
    let sleeps = clock.sleeps.borrow();
    assert_eq!(sleeps.len(), 39);
    assert!(
        sleeps
            .iter()
            .all(|gap| (6.0 * 0.8 - 1e-9..=6.0 * 1.2 + 1e-9).contains(gap)),
        "{sleeps:?}"
    );
    let mut distinct: Vec<i64> = sleeps
        .iter()
        .map(|gap| (gap * 1000.0).round() as i64)
        .collect();
    distinct.sort_unstable();
    distinct.dedup();
    assert!(distinct.len() > 5, "jitter must spread the gaps");
}

#[test]
fn low_ratelimit_header_slows_down() {
    let clock = Rc::new(FakeClock::default());
    let mut gate = throttle(&clock, 0.0, &[("a.example", 0.0)], false);
    gate.wait("a.example");
    let reading = headers(&[("X-RateLimit-Remaining", "1"), ("X-RateLimit-Reset", "40")]);
    gate.observe_headers("a.example", &reading);
    gate.wait("a.example");
    assert_eq!(*clock.sleeps.borrow(), [40.0]);
    assert!(!gate.notes.is_empty());
}

#[test]
fn plenty_remaining_changes_nothing() {
    let clock = Rc::new(FakeClock::default());
    let mut gate = throttle(&clock, 0.0, &[], false);
    gate.observe_headers("a.example", &headers(&[("X-RateLimit-Remaining", "50")]));
    assert!(gate.notes.is_empty());
}

#[test]
fn quota_pauses_host() {
    let clock = Rc::new(FakeClock::default());
    let mut gate = throttle(&clock, 0.0, &[], false);
    gate.pause("a.example", 100.0, "a.example: quota used up".into());
    assert!(gate.paused_for("a.example") > 99.0);
    assert_eq!(gate.paused_for("b.example"), 0.0);
    clock.now.set(101.0);
    assert_eq!(gate.paused_for("a.example"), 0.0);
    assert_eq!(gate.notes, ["a.example: quota used up"]);
}

#[test]
fn three_limited_answers_in_a_row_pause_the_host() {
    let clock = Rc::new(FakeClock::default());
    let mut gate = throttle(&clock, 0.0, &[], false);
    for _ in 1..PAUSE_AFTER_CONSECUTIVE_429 {
        assert!(!gate.record_limited("a.example"));
    }
    assert!(gate.record_limited("a.example"));
    assert!(gate.paused_for("a.example") > 0.0);
    clock.now.set(PAUSE_SECONDS + 1.0);
    assert_eq!(gate.paused_for("a.example"), 0.0);
}

#[test]
fn success_resets_the_count() {
    let clock = Rc::new(FakeClock::default());
    let mut gate = throttle(&clock, 0.0, &[], false);
    gate.record_limited("a.example");
    gate.record_limited("a.example");
    gate.record_ok("a.example");
    assert!(!gate.record_limited("a.example"));
}
