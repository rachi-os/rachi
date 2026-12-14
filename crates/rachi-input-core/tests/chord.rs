use proptest::prelude::*;
use rachi_input_core::{
    ChordAction, ChordSwitch, DeviceId, DeviceKey, DeviceLayouts, InputConfig, KeyCode, KeyEvent,
};

const ALTS: [KeyCode; 2] = [KeyCode::LeftAlt, KeyCode::RightAlt];
const SHIFTS: [KeyCode; 2] = [KeyCode::LeftShift, KeyCode::RightShift];

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent {
        code,
        pressed: true,
    }
}

fn release(code: KeyCode) -> KeyEvent {
    KeyEvent {
        code,
        pressed: false,
    }
}

fn count(machine: &mut ChordSwitch, events: &[KeyEvent]) -> usize {
    events
        .iter()
        .filter(|event| machine.feed(**event) == Some(ChordAction::SwitchLayout))
        .count()
}

fn any_code() -> impl Strategy<Value = KeyCode> {
    prop_oneof![
        Just(KeyCode::LeftAlt),
        Just(KeyCode::RightAlt),
        Just(KeyCode::LeftShift),
        Just(KeyCode::RightShift),
        Just(KeyCode::Other),
    ]
}

fn chord(
    alt: KeyCode,
    shift: KeyCode,
    alt_first: bool,
    repeats: usize,
    alt_released_first: bool,
) -> Vec<KeyEvent> {
    let (first, second) = if alt_first {
        (alt, shift)
    } else {
        (shift, alt)
    };
    let mut events = vec![press(first), press(second)];
    events.extend(std::iter::repeat_n(press(second), repeats));
    let (gone_first, gone_last) = if alt_released_first {
        (alt, shift)
    } else {
        (shift, alt)
    };
    events.extend([release(gone_first), release(gone_last)]);
    events
}

proptest! {
    #[test]
    fn switch_fires_once_per_chord_in_any_order(
        alt in 0..2usize,
        shift in 0..2usize,
        alt_first in any::<bool>(),
        alt_released_first in any::<bool>(),
        repeats in 0..5usize,
        chords in 1..4usize,
    ) {
        let mut machine = ChordSwitch::new();
        let events = chord(ALTS[alt], SHIFTS[shift], alt_first, repeats, alt_released_first);
        for _ in 0..chords {
            prop_assert_eq!(count(&mut machine, &events), 1);
        }
    }

    #[test]
    fn released_chord_resets(alt in 0..2usize, shift in 0..2usize) {
        let mut machine = ChordSwitch::new();
        let mut events = chord(ALTS[alt], SHIFTS[shift], true, 0, true);
        events.extend([press(KeyCode::Other), release(KeyCode::Other)]);
        events.extend(chord(ALTS[alt], SHIFTS[shift], false, 1, false));
        prop_assert_eq!(count(&mut machine, &events), 2);
    }

    #[test]
    fn another_key_during_the_chord_blocks_it(
        alt in 0..2usize,
        shift in 0..2usize,
        before_second in any::<bool>(),
    ) {
        let mut machine = ChordSwitch::new();
        let mut events = vec![press(ALTS[alt])];
        if before_second {
            events.push(press(KeyCode::Other));
        }
        events.push(press(SHIFTS[shift]));
        if !before_second {
            events.push(press(KeyCode::Other));
        }
        events.extend([release(KeyCode::Other), release(SHIFTS[shift]), release(ALTS[alt])]);
        prop_assert_eq!(count(&mut machine, &events), 0);
        prop_assert_eq!(count(&mut machine, &chord(ALTS[alt], SHIFTS[shift], true, 0, true)), 1);
    }

    #[test]
    fn no_event_sequence_fires_without_both_modifiers(
        codes in proptest::collection::vec((any_code(), any::<bool>()), 0..40),
    ) {
        let mut machine = ChordSwitch::new();
        let mut alt_seen = false;
        let mut shift_seen = false;
        for (code, pressed) in codes {
            alt_seen |= pressed && ALTS.contains(&code);
            shift_seen |= pressed && SHIFTS.contains(&code);
            let fired = machine.feed(KeyEvent { code, pressed }).is_some();
            prop_assert!(!fired || (alt_seen && shift_seen));
        }
    }
}

fn layouts() -> DeviceLayouts {
    let config = InputConfig::parse(
        "[[keyboard]]\nmatch = { vendor = \"046d\", product = \"c52b\" }\nlayouts = [\"us\", \"ru\"]\n",
    )
    .unwrap();
    DeviceLayouts::new(config, "us")
}

proptest! {
    #[test]
    fn removed_device_returns_default_layout(switches in 0..9usize, vendor in any::<u16>()) {
        let mut state = layouts();
        let builtin = DeviceId(1);
        let external = DeviceId(2);
        state.add_device(builtin, &DeviceKey::new(0x046d, 0xc52b, None));
        for _ in 0..switches {
            state.switch(builtin);
        }
        let expected = if switches % 2 == 1 { "ru" } else { "us" };
        prop_assert_eq!(state.active_layout(), expected);
        let other_vendor = if vendor == 0x046d { 0 } else { vendor };
        prop_assert_eq!(state.add_device(external, &DeviceKey::new(other_vendor, 1, None)), "us");
        prop_assert_eq!(state.activate(builtin), expected);
        prop_assert_eq!(state.remove_device(builtin), "us");
        prop_assert_eq!(state.switch(builtin), "us");
        prop_assert_eq!(state.add_device(builtin, &DeviceKey::new(0x046d, 0xc52b, None)), "us");
    }
}

#[test]
fn device_without_a_rule_stays_on_the_default() {
    let mut state = layouts();
    state.add_device(DeviceId(7), &DeviceKey::new(1, 2, None));
    assert_eq!(state.switch(DeviceId(7)), "us");
}

#[test]
fn no_event_payload_in_debug_output() {
    let mut machine = ChordSwitch::new();
    machine.feed(press(KeyCode::LeftAlt));
    machine.feed(press(KeyCode::Other));
    let event = KeyEvent {
        code: KeyCode::Other,
        pressed: true,
    };
    let text = format!("{machine:?} {event:?} {:?}", KeyCode::Other);
    assert!(text.contains("Other"));
    assert!(
        !text
            .chars()
            .any(|ch| ch.is_ascii_digit() && ch != '0' && ch != '1'),
        "{text}"
    );
    assert_eq!(
        format!("{event:?}"),
        "KeyEvent { code: Other, pressed: true }"
    );
}
