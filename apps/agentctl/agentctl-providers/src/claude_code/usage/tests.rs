//! Ported from ccswitch's `test_usage_policy.py`: the parse and probe cases.

use serde_json::json;

use super::*;
use agentctl_core::usage::WindowKind;

/// Port of `test_parse_percent_scale_and_scoped`.
#[test]
fn parse_percent_scale_and_scoped() {
    let payload = json!({
        "five_hour": {"utilization": 37.0, "resets_at": "2026-10-23T14:00:00Z"},
        "seven_day": {"utilization": 1.0, "resets_at": 1_792_800_000},
        "limits": [
            {"kind": "weekly_scoped", "percent": 50, "scope": {"model": {"display_name": "Opus 5"}}},
            {"kind": "weekly_scoped", "percent": 50, "scope": {"model": {"display_name": "Opus 5"}}},
            {"kind": "five_hour", "percent": 10},
        ],
    });
    let limits = parse(&payload);
    let kinds: Vec<WindowKind> = limits.iter().map(|limit| limit.kind).collect();
    assert_eq!(
        kinds,
        [WindowKind::Session, WindowKind::Weekly, WindowKind::Scoped]
    );
    assert_eq!(limits[0].used, 0.37);
    assert_eq!(limits[1].used, 0.01);
    assert_eq!(limits[2].used, 0.5);
    assert_eq!(limits[2].label, "Opus 5 · week");
    assert_eq!(limits[0].resets_at_ms, Some(1_792_764_000_000));
    assert_eq!(limits[1].resets_at_ms, Some(1_792_800_000_000));
    assert_eq!(limits[2].resets_at_ms, None);
}

/// Port of `test_fraction_scale`.
#[test]
fn fraction_scale() {
    let limits =
        parse(&json!({"five_hour": {"utilization": 0.5}, "seven_day": {"utilization": 0.25}}));
    let used: Vec<f64> = limits.iter().map(|limit| limit.used).collect();
    assert_eq!(used, [0.5, 0.25]);
}

#[test]
fn oauth_apps_week_wins_and_bad_values_are_left_out() {
    let limits = parse(&json!({
        "five_hour": {"utilization": -3},
        "seven_day_oauth_apps": {"utilization": "40%"},
        "seven_day": {"utilization": 90},
        "limits": [{"kind": "monthly", "percent": 5, "scope": {"model": {"id": "m-1"}}}],
    }));
    let summary: Vec<(&str, f64)> = limits
        .iter()
        .map(|limit| (limit.label.as_str(), limit.used))
        .collect();
    assert_eq!(summary, [("Week", 0.4), ("m-1 · month", 0.05)]);
    assert!(parse(&json!({})).is_empty());
}

/// Port of `test_probe_errors`, with the 429 and success cases.
#[test]
fn probe_errors() {
    let unauthorized = |_: &UsageRequest| Err(FetchError::Http(401));
    assert_eq!(
        probe("t", &unauthorized),
        UsageProbe::Failed {
            auth: true,
            error: "sign-in expired or revoked".to_string()
        }
    );
    let empty = |_: &UsageRequest| Ok(json!({}));
    assert!(matches!(
        probe("t", &empty),
        UsageProbe::Failed { auth: false, .. }
    ));
    let busy = |_: &UsageRequest| Err(FetchError::Http(429));
    assert_eq!(
        probe("t", &busy),
        UsageProbe::Failed {
            auth: false,
            error: "the server asks to wait (429)".to_string()
        }
    );
    let offline = |_: &UsageRequest| Err(FetchError::Unreachable("timeout".to_string()));
    assert!(matches!(
        probe("t", &offline),
        UsageProbe::Failed { error, .. } if error == "no connection: timeout"
    ));
}

#[test]
fn probe_sends_the_documented_request_and_returns_limits() {
    let echo = |request: &UsageRequest| {
        assert_eq!(request.url, "https://api.anthropic.com/api/oauth/usage");
        assert!(
            request
                .headers
                .contains(&("Authorization".into(), "Bearer t".into()))
        );
        assert!(!format!("{request:?}").contains("Bearer"));
        Ok(json!({"five_hour": {"utilization": 20}}))
    };
    let UsageProbe::Found(limits) = probe("t", &echo) else {
        panic!("a readable payload must be found");
    };
    assert_eq!(limits.len(), 1);
    assert_eq!(limits[0].used, 0.2);
}
