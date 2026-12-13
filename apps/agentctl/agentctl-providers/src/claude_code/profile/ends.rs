//! When a subscription runs out. Anthropic publishes no end date for a paid
//! period, only the start, so a renewal is computed from that start and the
//! billing period, and always marked as an estimate. A Claude Code trial
//! carries a real end date and is exact.

use super::Snapshot;
use agentctl_core::time::Moment;

/// Statuses that mean the subscription will not renew.
const ENDED_STATUSES: [&str; 5] = ["canceled", "cancelled", "ended", "expired", "non_renewing"];

/// The billing period a renewal date is computed under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Monthly,
    Yearly,
    /// Compute nothing (the user does not want a guess).
    Off,
}

impl Period {
    fn months(self) -> Option<u32> {
        match self {
            Self::Monthly => Some(1),
            Self::Yearly => Some(12),
            Self::Off => None,
        }
    }
}

/// Why the date is the date it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndKind {
    Trial,
    Renewal,
    Canceled,
}

/// A subscription end; `at` and `kind` are `None` when nothing is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ending {
    pub at: Option<Moment>,
    pub kind: Option<EndKind>,
    pub estimated: bool,
}

impl Ending {
    pub const NONE: Self = Self {
        at: None,
        kind: None,
        estimated: false,
    };
}

/// When the subscription next ends. A trial still running wins and is exact.
/// A paid plan gets the next anniversary of its start under `period`: an
/// estimate, wrong if the real billing period differs. A free plan gets
/// nothing: there is nothing to renew and its cancellation is already past.
pub fn ends(snapshot: &Snapshot, period: Period, now: &Moment) -> Ending {
    if let Some(trial) = Moment::parse(&snapshot.trial_ends_at).filter(|trial| trial > now) {
        return Ending {
            at: Some(trial),
            kind: Some(EndKind::Trial),
            estimated: false,
        };
    }
    let (Some(started), Some(step)) = (Moment::parse(&snapshot.started_at), period.months()) else {
        return Ending::NONE;
    };
    if snapshot.is_free() {
        return Ending::NONE;
    }
    let canceled = ENDED_STATUSES.contains(&snapshot.status.to_lowercase().as_str());
    Ending {
        at: Some(next_anniversary(&started, now, step)),
        kind: Some(if canceled {
            EndKind::Canceled
        } else {
            EndKind::Renewal
        }),
        estimated: true,
    }
}

/// The first `started + n * step` months that lies after `now`.
fn next_anniversary(started: &Moment, now: &Moment, step: u32) -> Moment {
    let months = (now.year() - started.year()) * 12 + now.month() as i32 - started.month() as i32;
    let mut count = months.max(0) as u32 / step;
    let mut at = started.add_months(count * step);
    while at <= *now {
        count += 1;
        at = started.add_months(count * step);
    }
    at
}
