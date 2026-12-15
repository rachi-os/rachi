//! The time the pause is measured in: `CLOCK_BOOTTIME`, since boot, counting while the machine
//! sleeps and untouched by a change of the wall clock, so neither can shorten a pause.

use std::time::Duration;

use rustix::time::{ClockId, clock_gettime};

pub trait Clock {
    /// The time since boot.
    fn now(&self) -> Duration;
}

pub struct Boottime;

impl Clock for Boottime {
    fn now(&self) -> Duration {
        let reading = clock_gettime(ClockId::Boottime);
        Duration::new(
            u64::try_from(reading.tv_sec).unwrap_or(0),
            u32::try_from(reading.tv_nsec).unwrap_or(0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boottime_does_not_run_backwards() {
        let first = Boottime.now();
        let second = Boottime.now();
        assert!(first > Duration::ZERO);
        assert!(second >= first);
    }
}
