use rachi_wm::{Window, WindowId, WindowState};
use serde_json::json;

use super::Fixture;
use crate::route::{DESKTOP_TOPICS, Routed, WM_WINDOWS};

fn window(id: u64, title: &str) -> Window {
    Window {
        id: WindowId(id),
        app_id: Some("contract".to_owned()),
        title: Some(title.to_owned()),
        workspace: None,
        output: None,
        geometry: None,
        state: WindowState::default(),
        pid: None,
    }
}

pub(super) fn desktop_data_only_from_wm_topics(fixture: &dyn Fixture) {
    for topic in DESKTOP_TOPICS {
        assert!(topic.starts_with("wm."), "{topic}");
    }

    let listed = vec![window(1, "from wm")];
    assert_eq!(
        fixture.publish(WM_WINDOWS, &json!(listed)),
        Ok(Routed::Applied)
    );
    assert_eq!(fixture.desktop().windows, listed);

    for foreign in ["niri.windows", "compositor.windows", "windows"] {
        let other = vec![window(2, "from somewhere else")];
        assert_eq!(
            fixture.publish(foreign, &json!(other)),
            Ok(Routed::Ignored),
            "{foreign}"
        );
        assert_eq!(
            fixture.desktop().windows,
            listed,
            "{foreign} changed the desktop"
        );
    }

    let malformed = fixture
        .publish(WM_WINDOWS, &json!({ "not": "a list" }))
        .expect_err("a payload that is not a window list is refused");
    assert_eq!(malformed.id(), "input.invalid");
    assert_eq!(fixture.desktop().windows, listed);
}
