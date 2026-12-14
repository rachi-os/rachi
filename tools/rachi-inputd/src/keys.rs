//! The only place where an evdev key code is read: the four modifiers of the layout chord.

use rachi_input_core::{KeyCode, KeyEvent};

use crate::device::RawKey;

const KEY_LEFTSHIFT: u16 = 42;
const KEY_RIGHTSHIFT: u16 = 54;
const KEY_LEFTALT: u16 = 56;
const KEY_RIGHTALT: u16 = 100;

/// Every other code becomes `Other`, which carries nothing.
pub fn chord_event(key: RawKey) -> KeyEvent {
    let code = match key.code {
        KEY_LEFTSHIFT => KeyCode::LeftShift,
        KEY_RIGHTSHIFT => KeyCode::RightShift,
        KEY_LEFTALT => KeyCode::LeftAlt,
        KEY_RIGHTALT => KeyCode::RightAlt,
        _ => KeyCode::Other,
    };
    KeyEvent {
        code,
        pressed: key.pressed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_modifiers_are_told_apart_and_everything_else_is_other() {
        let code_of = |code| chord_event(RawKey::from_evdev(code, 1).unwrap()).code;
        assert_eq!(code_of(56), KeyCode::LeftAlt);
        assert_eq!(code_of(100), KeyCode::RightAlt);
        assert_eq!(code_of(42), KeyCode::LeftShift);
        assert_eq!(code_of(54), KeyCode::RightShift);
        assert_eq!(code_of(30), KeyCode::Other);
    }

    #[test]
    fn a_repeat_is_a_press_and_other_values_are_no_key_event() {
        assert!(RawKey::from_evdev(30, 2).unwrap().pressed);
        assert!(!RawKey::from_evdev(30, 0).unwrap().pressed);
        assert!(RawKey::from_evdev(30, 3).is_none());
    }
}
