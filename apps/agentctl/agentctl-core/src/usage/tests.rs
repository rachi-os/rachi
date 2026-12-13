use serde_json::json;

use super::*;

pub(crate) const NOW: i64 = 1_792_756_800_000; // 2026-10-23T12:00:00Z
const HOUR: i64 = 3_600_000;

fn limit(kind: WindowKind, used: f64, resets_at_ms: Option<i64>) -> Limit {
    Limit {
        kind,
        label: String::new(),
        used,
        resets_at_ms,
        aged: false,
    }
}

/// Port of `test_age_resets_elapsed_windows`.
#[test]
fn age_resets_elapsed_windows() {
    let limits = [
        limit(WindowKind::Session, 1.0, Some(NOW - HOUR)),
        limit(WindowKind::Weekly, 0.4, Some(NOW + 30 * HOUR)),
    ];
    let aged = age(&limits, NOW);
    assert_eq!(aged[0].used, 0.0);
    assert!(aged[0].aged);
    assert_eq!(aged[0].resets_at_ms, None);
    assert_eq!(aged[1].used, 0.4);
    assert!(!aged[1].aged);
}

#[test]
fn a_window_resetting_exactly_now_is_empty() {
    let aged = age(&[limit(WindowKind::Session, 0.9, Some(NOW))], NOW);
    assert!(aged[0].aged);
}

#[test]
fn peak_is_the_fullest_window_and_zero_without_windows() {
    assert_eq!(peak(&[]), 0.0);
    let limits = [
        limit(WindowKind::Session, 0.2, None),
        limit(WindowKind::Weekly, 0.7, None),
    ];
    assert_eq!(peak(&limits), 0.7);
    assert_eq!(window(&limits, WindowKind::Weekly).unwrap().used, 0.7);
    assert!(window(&limits, WindowKind::Scoped).is_none());
}

#[test]
fn iso_text_round_trips_and_offsets_count() {
    assert_eq!(parse_time("2026-10-23T12:00:00Z"), Some(NOW));
    assert_eq!(parse_time("2026-10-23T14:00:00+02:00"), Some(NOW));
    assert_eq!(parse_time("2026-10-23T12:00:00"), Some(NOW));
    assert_eq!(parse_time("2026-10-23 12:00:00.250Z"), Some(NOW + 250));
    assert_eq!(parse_time("2026-10-23"), Some(NOW - 12 * HOUR));
    assert_eq!(format_time(NOW), "2026-10-23T12:00:00+00:00");
    assert_eq!(parse_time(&format_time(NOW + 250)), Some(NOW + 250));
    assert_eq!(parse_time("1969-12-31T23:59:59Z"), Some(-1000));
    for bad in ["", "soon", "2026-13-01T00:00:00Z", "2026-10-23T25:00:00Z"] {
        assert_eq!(parse_time(bad), None, "{bad:?}");
    }
}

#[test]
fn reset_time_reads_epochs_in_seconds_and_milliseconds() {
    assert_eq!(reset_time(&json!(1_792_800_000)), Some(1_792_800_000_000));
    assert_eq!(reset_time(&json!("1792800000000")), Some(1_792_800_000_000));
    assert_eq!(reset_time(&json!("2026-10-23T12:00:00Z")), Some(NOW));
    assert!(format_time(reset_time(&json!(1_792_800_000)).unwrap()).starts_with("2026-10-"));
    for missing in [
        json!(null),
        json!(""),
        json!("  "),
        json!("junk"),
        json!(true),
    ] {
        assert_eq!(reset_time(&missing), None, "{missing}");
    }
}

#[test]
fn normalize_reads_both_scales() {
    assert_eq!(normalize(&json!(37.0), true), Some(0.37));
    assert_eq!(normalize(&json!(1.0), true), Some(0.01));
    assert_eq!(normalize(&json!(0.5), false), Some(0.5));
    assert_eq!(normalize(&json!(50), false), Some(0.5));
    assert_eq!(normalize(&json!("25%"), false), Some(0.25));
    assert_eq!(normalize(&json!(250), false), Some(1.0));
    for unusable in [json!(-1), json!(null), json!("n/a"), json!([])] {
        assert_eq!(normalize(&unusable, false), None, "{unusable}");
    }
}
