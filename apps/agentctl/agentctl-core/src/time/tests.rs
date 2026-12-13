use super::*;

const NOON: i64 = 1_792_756_800_000; // 2026-10-23T12:00:00Z
const HOUR: i64 = 3_600_000;

fn millis(text: &str) -> Option<i64> {
    Moment::parse(text).map(|moment| moment.millis())
}

#[test]
fn iso_text_round_trips_and_offsets_count() {
    assert_eq!(millis("2026-10-23T12:00:00Z"), Some(NOON));
    assert_eq!(millis("2026-10-23T12:00:00z"), Some(NOON));
    assert_eq!(millis("2026-10-23T14:00:00+02:00"), Some(NOON));
    assert_eq!(millis("2026-10-23T14:00:00+0200"), Some(NOON));
    assert_eq!(millis("2026-10-23T12:00:00"), Some(NOON));
    assert_eq!(millis("2026-10-23 12:00:00.250Z"), Some(NOON + 250));
    assert_eq!(millis("2026-10-23T12:00:00.251872Z"), Some(NOON + 251));
    assert_eq!(millis("2026-10-23"), Some(NOON - 12 * HOUR));
    assert_eq!(
        Moment::from_millis(NOON).to_string(),
        "2026-10-23T12:00:00+00:00"
    );
    let fractional = Moment::from_millis(NOON + 250);
    assert_eq!(Moment::parse(&fractional.to_string()), Some(fractional));
    assert_eq!(millis("1969-12-31T23:59:59Z"), Some(-1000));
    for bad in [
        "",
        "soon",
        "not a date",
        "2026-13-01T00:00:00Z",
        "2026-10-23T25:00:00Z",
        "2026-02-30T00:00:00Z",
    ] {
        assert_eq!(Moment::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn offsets_fold_into_utc_and_months_step_with_a_clamp() {
    let moment = Moment::parse("2026-10-17T20:00:00+03:00").unwrap();
    assert_eq!(moment.to_string(), "2026-10-17T17:00:00+00:00");
    let leap = Moment::parse("2024-01-31T10:30:00Z").unwrap();
    assert_eq!(leap.add_months(1).to_string(), "2024-02-29T10:30:00+00:00");
    assert_eq!(leap.add_months(13).to_string(), "2025-02-28T10:30:00+00:00");
    assert_eq!(leap.add_months(0), leap);
    assert_eq!((leap.year(), leap.month()), (2024, 1));
}

#[test]
fn calendar_fields_seconds_and_epochs() {
    let moment = Moment::new(2026, 11, 10, 16, 0, 0).unwrap();
    assert_eq!(moment.unix_seconds(), 1_794_326_400);
    assert_eq!(
        Moment::from_unix_seconds(0).to_string(),
        "1970-01-01T00:00:00+00:00"
    );
    assert_eq!(Moment::new(2026, 2, 29, 0, 0, 0), None);
    assert_eq!(Moment::new(2026, 1, 1, 24, 0, 0), None);
    assert_eq!(
        Moment::from_epoch(1_792_800_000).unwrap().millis(),
        1_792_800_000_000
    );
    assert_eq!(
        Moment::from_epoch(1_792_800_000_000).unwrap().millis(),
        1_792_800_000_000
    );
    assert!(Moment::now() > moment);
}
