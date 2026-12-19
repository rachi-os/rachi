//! The pace of `notify.view`: at most one view in [`VIEW_INTERVAL`], the newest one.

use std::time::{Duration, Instant};

/// A sender that steps a progress many times a second must not make the shell redraw as often.
pub const VIEW_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Default)]
pub struct Throttle {
    last_sent: Option<Instant>,
}

impl Throttle {
    /// How long to wait before a view may be sent at `now`; zero when it may go at once.
    pub fn wait_at(&self, now: Instant) -> Duration {
        self.last_sent.map_or(Duration::ZERO, |sent| {
            VIEW_INTERVAL.saturating_sub(now.saturating_duration_since(sent))
        })
    }

    pub fn sent_at(&mut self, now: Instant) {
        self.last_sent = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_view_goes_at_once() {
        assert_eq!(Throttle::default().wait_at(Instant::now()), Duration::ZERO);
    }

    #[test]
    fn a_view_after_one_waits_for_the_rest_of_the_interval() {
        let start = Instant::now();
        let mut throttle = Throttle::default();
        throttle.sent_at(start);
        assert_eq!(throttle.wait_at(start), VIEW_INTERVAL);
        assert_eq!(
            throttle.wait_at(start + Duration::from_millis(30)),
            Duration::from_millis(70)
        );
        assert_eq!(throttle.wait_at(start + VIEW_INTERVAL), Duration::ZERO);
        assert_eq!(
            throttle.wait_at(start + Duration::from_secs(5)),
            Duration::ZERO
        );
    }

    #[test]
    fn a_second_of_views_gives_at_most_ten() {
        let start = Instant::now();
        let mut throttle = Throttle::default();
        let mut sent = 0;
        for millisecond in 0..1000 {
            let now = start + Duration::from_millis(millisecond);
            if throttle.wait_at(now).is_zero() {
                throttle.sent_at(now);
                sent += 1;
            }
        }
        assert!(sent <= 10, "{sent} views");
    }
}
