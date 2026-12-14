use rachi_agent::ExitCode;
use rachi_caps::shell;
use serde_json::json;

use super::Fixture;
use crate::model::{Notification, OsdEvent, OsdKind};
use crate::route::{NOTIFY_EVENT, Routed};

fn notification(id: u32) -> Notification {
    Notification {
        id,
        app: "contract".to_owned(),
        summary: format!("summary {id}"),
        body: String::new(),
    }
}

pub(super) fn notifications_are_shown_not_owned(fixture: &dyn Fixture) {
    if !fixture.has(shell::NOTIFICATIONS_UI) {
        let refused = fixture
            .publish(NOTIFY_EVENT, &json!(notification(1)))
            .expect_err("a shell without shell.notifications_ui is refused");
        assert_eq!(refused.code(), ExitCode::Unsupported);
        assert!(fixture.shown_notifications().is_empty());
        return;
    }
    let (first, second) = (notification(1), notification(2));
    fixture.daemon_notify(&first);
    fixture.daemon_notify(&second);
    assert_eq!(
        fixture.shown_notifications(),
        [first.clone(), second.clone()]
    );

    fixture
        .host()
        .dismiss_notification(first.id)
        .expect("a dismiss is a request to the daemon");
    assert_eq!(
        fixture.daemon_history(),
        [first, second],
        "the shell deletes nothing from the history"
    );

    fixture.restart_host();
    assert_eq!(
        fixture.shown_notifications(),
        fixture.daemon_history(),
        "after a restart the shell shows what the daemon holds"
    );
}

pub(super) fn osd_follows_ipc_topics(fixture: &dyn Fixture) {
    let before = fixture.shown_osd().len();
    for (index, kind) in OsdKind::ALL.into_iter().enumerate() {
        let payload = json!({ "value": index });
        let routed = fixture.publish(kind.topic(), &payload);
        if fixture.has(shell::OSD) {
            assert_eq!(routed, Ok(Routed::Applied), "{}", kind.topic());
            assert_eq!(
                fixture.shown_osd().last(),
                Some(&OsdEvent { kind, payload })
            );
        } else {
            let refused = routed.expect_err("a shell without shell.osd is refused");
            assert_eq!(refused.code(), ExitCode::Unsupported);
        }
    }
    let shown = fixture.shown_osd().len();
    let expected = if fixture.has(shell::OSD) {
        before + OsdKind::ALL.len()
    } else {
        before
    };
    assert_eq!(shown, expected);

    let unrelated = fixture.publish("unrelated.topic", &json!({ "value": 1 }));
    assert_eq!(unrelated, Ok(Routed::Ignored));
    assert_eq!(
        fixture.shown_osd().len(),
        shown,
        "an unknown topic shows nothing"
    );
}
