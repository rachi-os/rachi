//! The `osd.*` topic (05.1, 01.6): the schema of its events and the limit of the publisher.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use rachi_osd_core::{Clock, Limits, OsdEvent, OsdPublisher, OsdState, Percent, Sink};

#[derive(Clone, Default)]
struct FakeClock(Rc<Cell<Duration>>);

impl FakeClock {
    fn advance(&self, by: Duration) {
        self.0.set(self.0.get() + by);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Duration {
        self.0.get()
    }
}

#[derive(Clone, Default)]
struct Sent(Rc<std::cell::RefCell<Vec<OsdEvent>>>);

impl Sink for Sent {
    fn send(&mut self, event: &OsdEvent) {
        self.0.borrow_mut().push(event.clone());
    }
}

fn volume(level: u8) -> OsdEvent {
    OsdEvent::Volume {
        level: Percent::new(level).unwrap(),
        muted: false,
        device: None,
    }
}

fn brightness(level: u8) -> OsdEvent {
    OsdEvent::Brightness {
        level: Percent::new(level).unwrap(),
        device: Some("intel_backlight".to_owned()),
    }
}

fn levels(sent: &Sent) -> Vec<u8> {
    sent.0
        .borrow()
        .iter()
        .map(|event| match event {
            OsdEvent::Volume { level, .. } | OsdEvent::Brightness { level, .. } => level.get(),
            OsdEvent::Layout { .. } => 255,
        })
        .collect()
}

#[test]
fn osd_event_schema_snapshot() {
    insta::assert_json_snapshot!("osd_topic_schemas", rachi_osd_core::topics::schemas());
}

#[test]
fn osd_events_are_rate_limited_and_coalesced() {
    let clock = FakeClock::default();
    let sent = Sent::default();
    let mut publisher = OsdPublisher::new(clock.clone(), sent.clone(), Limits::default());
    let window = Limits::default().window();

    publisher.publish(volume(10));
    assert_eq!(levels(&sent), [10], "the first event goes at once");

    for level in 11..=20 {
        clock.advance(Duration::from_millis(1));
        publisher.publish(volume(level));
    }
    assert_eq!(levels(&sent), [10], "the burst inside the window is held");

    publisher.publish(brightness(50));
    assert_eq!(levels(&sent), [10, 50], "another kind has its own window");

    clock.advance(window);
    publisher.flush();
    assert_eq!(
        levels(&sent),
        [10, 50, 20],
        "the last value of the burst wins"
    );
    assert_eq!(publisher.next_due(), None);

    clock.advance(window);
    publisher.publish(volume(20));
    publisher.flush();
    assert_eq!(levels(&sent), [10, 50, 20], "the same value is merged");

    publisher.publish(volume(30));
    assert_eq!(levels(&sent), [10, 50, 20, 30]);
    clock.advance(Duration::from_millis(1));
    publisher.publish(volume(40));
    clock.advance(Duration::from_millis(1));
    publisher.publish(volume(30));
    clock.advance(window);
    publisher.flush();
    assert_eq!(
        levels(&sent),
        [10, 50, 20, 30],
        "a burst that ends where it began sends nothing"
    );
}

#[test]
fn a_held_value_is_due_when_its_window_ends() {
    let clock = FakeClock::default();
    let mut publisher = OsdPublisher::new(clock.clone(), Sent::default(), Limits::default());
    publisher.publish(volume(1));
    clock.advance(Duration::from_millis(10));
    publisher.publish(volume(2));
    assert_eq!(
        publisher.next_due(),
        Some(Limits::default().window() - Duration::from_millis(10))
    );
}

#[test]
fn a_level_above_one_hundred_is_refused() {
    assert!(Percent::new(101).is_none());
    let refused =
        serde_json::from_str::<OsdEvent>(r#"{"type":"brightness","level":101,"device":null}"#);
    assert!(refused.is_err());
}

#[test]
fn the_state_keeps_the_last_value_of_each_kind() {
    let mut state = OsdState::default();
    state.apply(&volume(5));
    state.apply(&volume(7));
    state.apply(&brightness(40));
    assert_eq!(state.volume, Some(volume(7)));
    assert_eq!(state.brightness, Some(brightness(40)));
    assert_eq!(state.layout, None);
}

#[test]
fn an_event_roundtrips_and_an_unknown_field_is_ignored() {
    let event = OsdEvent::Layout {
        name: "us".to_owned(),
        short: "EN".to_owned(),
    };
    let text = serde_json::to_string(&event).unwrap();
    assert_eq!(text, r#"{"type":"layout","name":"us","short":"EN"}"#);
    let later = r#"{"type":"layout","name":"us","short":"EN","flag":"x"}"#;
    assert_eq!(serde_json::from_str::<OsdEvent>(later).unwrap(), event);
}
