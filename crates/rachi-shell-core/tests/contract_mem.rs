//! The contract on the shell in memory, with all its capabilities and with
//! few of them, so that both branches of every capability run.

use std::sync::Mutex;

use rachi_caps::{CapSet, shell};
use rachi_shell_core::contract::{self, Fixture};
use rachi_shell_core::{
    Desktop, MemShellHost, NOTIFY_EVENT, NOTIFY_STATE, Notification, OsdEvent, Result, Routed,
    ShellHost, route_topic,
};
use serde_json::{Value, json};

struct MemFixture {
    host: MemShellHost,
    history: Mutex<Vec<Notification>>,
}

impl MemFixture {
    fn with_caps(caps: CapSet) -> Self {
        Self {
            host: MemShellHost::with_caps(caps),
            history: Mutex::default(),
        }
    }

    fn full() -> Self {
        Self::with_caps(CapSet::of(&shell::ALL))
    }
}

impl Fixture for MemFixture {
    fn host(&self) -> &dyn ShellHost {
        &self.host
    }

    fn publish(&self, topic: &str, payload: &Value) -> Result<Routed> {
        route_topic(&self.host, topic, payload)
    }

    fn daemon_notify(&self, notification: &Notification) {
        self.history.lock().unwrap().push(notification.clone());
        self.publish(NOTIFY_EVENT, &json!(notification)).unwrap();
    }

    fn daemon_history(&self) -> Vec<Notification> {
        self.history.lock().unwrap().clone()
    }

    fn restart_host(&self) {
        self.host.restart();
        self.publish(NOTIFY_STATE, &json!(self.daemon_history()))
            .unwrap();
    }

    fn shown_notifications(&self) -> Vec<Notification> {
        self.host.shown_notifications()
    }

    fn shown_osd(&self) -> Vec<OsdEvent> {
        self.host.shown_osd()
    }

    fn desktop(&self) -> Desktop {
        self.host.desktop()
    }
}

#[test]
fn every_case_passes_with_all_caps() {
    contract::run_all(&MemFixture::full());
}

#[test]
fn notifications_are_shown_not_owned() {
    contract::CASES
        .iter()
        .find(|(name, _)| *name == "notifications_are_shown_not_owned")
        .expect("the case exists")
        .1(&MemFixture::full());
}

#[test]
fn osd_follows_ipc_topics() {
    contract::CASES
        .iter()
        .find(|(name, _)| *name == "osd_follows_ipc_topics")
        .expect("the case exists")
        .1(&MemFixture::full());
}

#[test]
fn desktop_data_only_from_wm_topics() {
    contract::CASES
        .iter()
        .find(|(name, _)| *name == "desktop_data_only_from_wm_topics")
        .expect("the case exists")
        .1(&MemFixture::full());
}

#[test]
fn every_case_passes_without_the_ui_caps() {
    let caps = CapSet::of(&shell::ALL)
        .without(shell::OSD)
        .without(shell::NOTIFICATIONS_UI);
    contract::run_all(&MemFixture::with_caps(caps));
}

#[test]
fn the_cases_are_the_three_of_group_1() {
    let names: Vec<&str> = contract::CASES.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        [
            "notifications_are_shown_not_owned",
            "osd_follows_ipc_topics",
            "desktop_data_only_from_wm_topics"
        ]
    );
}
