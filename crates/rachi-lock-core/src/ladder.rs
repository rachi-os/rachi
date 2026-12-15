//! The growing pause after wrong passwords (22.2, owner decision 2026-12-15): 3 wrong in a row
//! pause the input for 5 minutes, 2 more for 15, 2 more for 20, and every 2 more after that for 20
//! again. A right password clears everything.
//!
//! Pure: the state is the number of wrong passwords in a row and the end of the pause, and time is
//! an input (a [`Duration`] since boot, from `CLOCK_BOOTTIME`), so a test never waits.

use std::time::Duration;

/// One rung: once `after` wrong passwords are in a row, input is closed for `pause`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub after: u32,
    pub pause: Duration,
}

/// The rungs, in order. Past the last one a rung comes every [`REPEAT_EVERY`] wrong passwords with
/// the pause of the last.
pub const STEPS: [Step; 3] = [
    Step {
        after: 3,
        pause: Duration::from_secs(300),
    },
    Step {
        after: 5,
        pause: Duration::from_secs(900),
    },
    Step {
        after: 7,
        pause: Duration::from_secs(1200),
    },
];

/// Wrong passwords between two rungs past the last of [`STEPS`].
pub const REPEAT_EVERY: u32 = 2;

/// The longest pause there is; a stored end further away than this is not believed.
pub const LONGEST_PAUSE: Duration = STEPS[STEPS.len() - 1].pause;

/// The pause that begins with the `wrong`-th wrong password in a row, if a rung is there.
pub fn pause_after(wrong: u32) -> Option<Duration> {
    let last = STEPS[STEPS.len() - 1];
    if wrong > last.after {
        return (wrong - last.after)
            .is_multiple_of(REPEAT_EVERY)
            .then_some(last.pause);
    }
    STEPS
        .iter()
        .find(|step| step.after == wrong)
        .map(|step| step.pause)
}

/// The state: wrong passwords in a row, and when the running pause ends (since boot).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ladder {
    wrong: u32,
    paused_until: Option<Duration>,
}

impl Ladder {
    /// Nothing wrong yet.
    pub const fn new() -> Self {
        Self {
            wrong: 0,
            paused_until: None,
        }
    }

    /// The state from a file that cannot be read: it is taken as the first rung reached just now,
    /// so a damaged file gives no free tries and no lock-out for good (a pause of the first rung).
    pub fn distrusted(now: Duration) -> Self {
        let first = STEPS[0];
        Self {
            wrong: first.after,
            paused_until: Some(now + first.pause),
        }
    }

    /// A state read back from storage. An end further off than any pause can be is not believed
    /// (a copy from another boot, a hand edit): it is cut to the longest pause from `now`.
    pub fn restore(wrong: u32, paused_until: Option<Duration>, now: Duration) -> Self {
        Self {
            wrong,
            paused_until: paused_until.map(|end| end.min(now + LONGEST_PAUSE)),
        }
    }

    pub fn wrong(&self) -> u32 {
        self.wrong
    }

    pub fn paused_until(&self) -> Option<Duration> {
        self.paused_until
    }

    /// How long input stays closed; `None` once `now` reached the end (the end itself is open).
    pub fn remaining(&self, now: Duration) -> Option<Duration> {
        self.paused_until
            .and_then(|end| end.checked_sub(now))
            .filter(|left| !left.is_zero())
    }

    /// Counts one more wrong password and returns the pause that this begins, if any. Called
    /// before the password is checked and undone by [`Ladder::clear`] on a right one. Does nothing
    /// during a pause: the caller refuses such an attempt before it comes here.
    pub fn count_wrong(&mut self, now: Duration) -> Option<Duration> {
        if self.remaining(now).is_some() {
            return None;
        }
        self.wrong = self.wrong.saturating_add(1);
        self.paused_until = pause_after(self.wrong).map(|pause| now + pause);
        self.remaining(now)
    }

    /// A right password: the count and the pause are gone.
    pub fn clear(&mut self) {
        *self = Self::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    #[test]
    fn the_whole_ladder_as_a_table() {
        let table: [(u32, Option<u64>); 14] = [
            (0, None),
            (1, None),
            (2, None),
            (3, Some(300)),
            (4, None),
            (5, Some(900)),
            (6, None),
            (7, Some(1200)),
            (8, None),
            (9, Some(1200)),
            (10, None),
            (11, Some(1200)),
            (12, None),
            (13, Some(1200)),
        ];
        for (wrong, pause) in table {
            assert_eq!(pause_after(wrong), pause.map(secs), "after {wrong}");
        }
        assert_eq!(pause_after(u32::MAX), Some(secs(1200)), "odd");
        assert_eq!(pause_after(u32::MAX - 1), None);
    }

    /// Counts wrong passwords at 1000 s, waiting out any pause, and lists the pause of each.
    fn run_to(total: u32) -> Vec<Option<Duration>> {
        let mut ladder = Ladder::new();
        let mut now = secs(1000);
        let mut pauses = Vec::new();
        for _ in 0..total {
            let pause = ladder.count_wrong(now);
            pauses.push(pause);
            now += pause.unwrap_or_default();
        }
        pauses
    }

    #[test]
    fn counting_follows_the_table() {
        let pauses = run_to(10);
        let expected = [0, 0, 300, 0, 900, 0, 1200, 0, 1200, 0]
            .map(|count| if count == 0 { None } else { Some(secs(count)) });
        assert_eq!(pauses, expected);
    }

    #[test]
    fn a_right_password_resets_at_every_rung() {
        for wrong in 0..=12 {
            let mut ladder = Ladder::new();
            let mut now = secs(5);
            for _ in 0..wrong {
                now += ladder.count_wrong(now).unwrap_or_default();
            }
            ladder.clear();
            assert_eq!(ladder, Ladder::new(), "after {wrong} wrong");
            assert_eq!(ladder.count_wrong(now), None);
            assert_eq!(ladder.count_wrong(now), None);
            assert_eq!(ladder.count_wrong(now), Some(secs(300)), "starts again");
        }
    }

    #[test]
    fn the_pause_is_closed_until_its_end_and_open_at_it() {
        let mut ladder = Ladder::new();
        let start = secs(10_000);
        ladder.count_wrong(start);
        ladder.count_wrong(start);
        assert_eq!(ladder.count_wrong(start), Some(secs(300)));
        let end = start + secs(300);
        assert_eq!(ladder.remaining(start), Some(secs(300)));
        assert_eq!(ladder.remaining(end - secs(1)), Some(secs(1)));
        assert_eq!(ladder.remaining(end), None, "the exact end is open");
        assert_eq!(ladder.remaining(end + secs(1)), None);
        assert_eq!(ladder.wrong(), 3, "the count outlives the pause");
    }

    #[test]
    fn a_count_during_a_pause_changes_nothing() {
        let mut ladder = Ladder::new();
        let start = secs(50);
        for _ in 0..3 {
            ladder.count_wrong(start);
        }
        let before = ladder;
        assert_eq!(ladder.count_wrong(start + secs(10)), None);
        assert_eq!(ladder, before);
    }

    #[test]
    fn a_stored_end_far_in_the_future_is_cut() {
        let now = secs(100);
        let far = Duration::from_secs(10_000_000);
        let ladder = Ladder::restore(3, Some(far), now);
        assert_eq!(ladder.remaining(now), Some(LONGEST_PAUSE));
        let honest = Ladder::restore(3, Some(now + secs(7)), now);
        assert_eq!(honest.remaining(now), Some(secs(7)));
    }

    #[test]
    fn a_distrusted_state_pauses_for_the_first_rung_and_goes_on() {
        let now = secs(100);
        let mut ladder = Ladder::distrusted(now);
        assert_eq!(ladder.remaining(now), Some(secs(300)));
        assert_eq!(
            ladder.count_wrong(now + secs(300)),
            None,
            "the 4th: no rung"
        );
        assert_eq!(ladder.count_wrong(now + secs(300)), Some(secs(900)));
    }
}
