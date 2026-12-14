//! The loop over fake devices: the chord, per keyboard, and consent.

use std::sync::Arc;

use rachi_input_core::DeviceId;
use rachi_inputd::device::{NoKeyboard, SourceEvent};
use rachi_inputd::engine::Engine;
use rachi_inputd::settings::Settings;
use rachi_paths::SystemPaths;

#[path = "common/fakes.rs"]
mod fakes;
use fakes::{Recorder, RecordingKeyboard, ScriptedSource, added, alt_shift, key};

const RULES: &str = r#"
[[keyboard]]
match = { vendor = "046d", product = "c52b" }
layouts = ["us", "ru"]
"#;

struct Setup {
    _root: tempfile::TempDir,
    settings: Arc<Settings>,
    recorder: Arc<Recorder>,
}

fn setup(consent: bool) -> Setup {
    let root = tempfile::tempdir().unwrap();
    let settings = Arc::new(Settings::load(SystemPaths::new(root.path())).unwrap());
    settings.replace_config(RULES).unwrap();
    settings.set_consent(consent).unwrap();
    Setup {
        _root: root,
        settings,
        recorder: Arc::default(),
    }
}

fn run(setup: &Setup, events: Vec<SourceEvent>) {
    Engine::new(
        ScriptedSource::new(events),
        NoKeyboard,
        Arc::clone(&setup.settings),
        setup.recorder.clone(),
        setup.recorder.clone(),
    )
    .run();
}

fn layouts(setup: &Setup) -> Vec<String> {
    setup.recorder.layouts.lock().unwrap().clone()
}

#[test]
fn chord_switches_layout() {
    let setup = setup(true);
    let mut events = vec![added(1, 0x046d, 0xc52b)];
    events.extend(alt_shift(1));
    events.extend(alt_shift(1));
    run(&setup, events);
    assert_eq!(layouts(&setup), ["ru", "us"]);
}

#[test]
fn each_keyboard_keeps_its_own_layout() {
    let setup = setup(true);
    let mut events = vec![added(1, 0x046d, 0xc52b), added(2, 0x1234, 0x5678)];
    events.extend(alt_shift(1));
    events.push(key(2, 30, 1));
    events.push(key(1, 30, 1));
    events.push(SourceEvent::Removed(DeviceId(1)));
    run(&setup, events);
    assert_eq!(layouts(&setup), ["ru", "us", "ru", "us"]);
}

#[test]
fn without_consent_no_key_is_looked_at() {
    let setup = setup(false);
    let mut events = vec![added(1, 0x046d, 0xc52b)];
    events.extend(alt_shift(1));
    run(&setup, events);
    assert_eq!(layouts(&setup), Vec::<String>::new());
}

#[test]
fn a_grabbed_device_passes_the_keys_on() {
    let setup = setup(true);
    let keyboard = RecordingKeyboard::default();
    Engine::new(
        ScriptedSource::new(vec![added(1, 0x046d, 0xc52b), key(1, 30, 1), key(1, 30, 0)])
            .grabbing(),
        keyboard.clone(),
        Arc::clone(&setup.settings),
        setup.recorder.clone(),
        setup.recorder.clone(),
    )
    .run();
    assert_eq!(keyboard.keys.lock().unwrap().len(), 2);
}

#[test]
fn a_grabbed_device_keeps_typing_while_consent_is_withdrawn() {
    let setup = setup(false);
    let keyboard = RecordingKeyboard::default();
    Engine::new(
        ScriptedSource::new(vec![added(1, 0x046d, 0xc52b), key(1, 30, 1), key(1, 30, 0)])
            .grabbing(),
        keyboard.clone(),
        Arc::clone(&setup.settings),
        setup.recorder.clone(),
        setup.recorder.clone(),
    )
    .run();
    assert_eq!(keyboard.keys.lock().unwrap().len(), 2);
    assert_eq!(layouts(&setup), Vec::<String>::new());
}

#[test]
fn withdrawn_consent_lets_go_of_the_keys_held_on_the_virtual_keyboard() {
    let setup = setup(true);
    let keyboard = RecordingKeyboard::default();
    let settings = Arc::clone(&setup.settings);
    Engine::new(
        ScriptedSource::new(vec![
            added(1, 0x046d, 0xc52b),
            key(1, 30, 1),
            SourceEvent::SettingsChanged,
        ])
        .grabbing()
        .before(2, move || settings.set_consent(false).unwrap()),
        keyboard.clone(),
        Arc::clone(&setup.settings),
        setup.recorder.clone(),
        setup.recorder.clone(),
    )
    .run();
    assert_eq!(*keyboard.releases.lock().unwrap(), 1);
}

#[test]
fn new_rules_apply_at_once_on_the_wake_without_a_device_event() {
    let setup = setup(true);
    let settings = Arc::clone(&setup.settings);
    let mut events = vec![added(1, 0x046d, 0xc52b)];
    events.extend(alt_shift(1));
    events.push(SourceEvent::SettingsChanged);
    let source = ScriptedSource::new(events).before(5, move || {
        settings
            .replace_config(
                "[[keyboard]]\nmatch = { vendor = \"046d\", product = \"c52b\" }\nlayouts = [\"de\", \"us\"]\n",
            )
            .unwrap();
    });
    Engine::new(
        source,
        NoKeyboard,
        Arc::clone(&setup.settings),
        setup.recorder.clone(),
        setup.recorder.clone(),
    )
    .run();
    assert_eq!(layouts(&setup), ["ru", "de"]);
}
