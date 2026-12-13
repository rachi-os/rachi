//! The name of a run: the moment it started, in a form fit for a file name.

use rachi_snap::Timestamp;

/// `20261210T043229Z`: sorts as time does and has no character a path
/// treats specially.
pub fn stamp(time: Timestamp) -> String {
    let (year, month, day, hour, minute, second) = time.civil();
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_sorts_as_time_does() {
        let early = Timestamp::from_civil(2026, 12, 9, 23, 59, 59).unwrap();
        let late = Timestamp::from_civil(2026, 12, 10, 4, 32, 29).unwrap();
        assert_eq!(stamp(late), "20261210T043229Z");
        assert!(stamp(early) < stamp(late));
    }
}
