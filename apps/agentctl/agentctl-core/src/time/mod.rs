//! The one time type of agentctl: a UTC moment in epoch milliseconds, with
//! just enough calendar to read ISO 8601, print it, and step by months. Every
//! crate uses this; there is no second parser or formatter. No date library.

mod calendar;
mod iso;
#[cfg(test)]
mod tests;

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use calendar::{civil_from_days, days_from_civil, days_in_month};

pub(crate) const MS_PER_SECOND: i64 = 1000;
pub(crate) const MS_PER_DAY: i64 = 86_400_000;
/// An epoch number at or above this is milliseconds, below it seconds.
const MILLISECONDS_THRESHOLD: i64 = 1_000_000_000_000;

/// Where the current time comes from. Services take it as a seam, so a test
/// decides what "now" is and nothing else reads the system clock.
pub trait Clock: Send {
    fn now(&self) -> Moment;
}

/// The real clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Moment {
        Moment::now()
    }
}

/// A point in time in UTC, millisecond precision. The derived `Ord` is
/// chronological.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Moment {
    millis: i64,
}

impl Moment {
    /// From milliseconds since the Unix epoch.
    pub fn from_millis(millis: i64) -> Self {
        Self { millis }
    }

    /// From whole seconds since the Unix epoch.
    pub fn from_unix_seconds(seconds: i64) -> Self {
        Self {
            millis: seconds.saturating_mul(MS_PER_SECOND),
        }
    }

    /// From an epoch number as providers write it: from 10^12 it is
    /// milliseconds, below that seconds. `None` on overflow.
    pub fn from_epoch(stamp: i64) -> Option<Self> {
        if stamp >= MILLISECONDS_THRESHOLD {
            Some(Self::from_millis(stamp))
        } else {
            stamp.checked_mul(MS_PER_SECOND).map(Self::from_millis)
        }
    }

    /// A moment from calendar fields; `None` when any of them is out of range.
    pub fn new(
        year: i32,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
    ) -> Option<Self> {
        let (year, month, day) = (i64::from(year), i64::from(month), i64::from(day));
        let valid = (1..=12).contains(&month)
            && (1..=days_in_month(year, month)).contains(&day)
            && hour < 24
            && minute < 60
            && second < 60;
        valid.then(|| {
            let in_day = (i64::from(hour) * 60 + i64::from(minute)) * 60 + i64::from(second);
            Self::from_millis(
                days_from_civil(year, month, day) * MS_PER_DAY + in_day * MS_PER_SECOND,
            )
        })
    }

    /// The current time.
    pub fn now() -> Self {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        Self::from_millis(millis)
    }

    /// Reads ISO 8601: `2026-10-17`, `2026-10-17T17:31:15.251872Z`,
    /// `2026-10-17 17:31:15+03:00`. A time without an offset is UTC; an offset
    /// is folded into UTC; fractions are cut to milliseconds. Anything else,
    /// including a day the month does not have, is `None`.
    pub fn parse(text: &str) -> Option<Self> {
        iso::parse_millis(text).map(Self::from_millis)
    }

    pub fn millis(&self) -> i64 {
        self.millis
    }

    /// Whole seconds since the Unix epoch, rounded down.
    pub fn unix_seconds(&self) -> i64 {
        self.millis.div_euclid(MS_PER_SECOND)
    }

    pub fn year(&self) -> i32 {
        self.civil().0 as i32
    }

    pub fn month(&self) -> u32 {
        self.civil().1 as u32
    }

    fn civil(&self) -> (i64, i64, i64) {
        civil_from_days(self.millis.div_euclid(MS_PER_DAY))
    }

    /// The same day-of-month and time `months` later, clamped to the last day
    /// of a shorter month (31 January plus one month is 28 or 29 February).
    pub fn add_months(&self, months: u32) -> Self {
        let (year, month, day) = self.civil();
        let index = month - 1 + i64::from(months);
        let year = year + index / 12;
        let month = index % 12 + 1;
        let day = day.min(days_in_month(year, month));
        let in_day = self.millis.rem_euclid(MS_PER_DAY);
        Self::from_millis(days_from_civil(year, month, day) * MS_PER_DAY + in_day)
    }
}

impl fmt::Display for Moment {
    /// `2026-10-23T14:00:00+00:00`; `.mmm` only when the milliseconds are not
    /// zero.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.civil();
        let in_day = self.millis.rem_euclid(MS_PER_DAY);
        let seconds = in_day / MS_PER_SECOND;
        write!(
            formatter,
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60,
        )?;
        match in_day % MS_PER_SECOND {
            0 => {}
            part => write!(formatter, ".{part:03}")?,
        }
        write!(formatter, "+00:00")
    }
}
