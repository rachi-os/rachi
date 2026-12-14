//! The keyboard the daemon types with: a uinput device made through the `evdev` crate.
//!
//! It exists only to give back the keys of a grabbed keyboard, so it is made with the ordinary keys
//! (codes 1..=255) and nothing else. Key codes pass through without being kept, except the codes
//! that are down at the moment, which [`release_all`](VirtualKeyboard::release_all) lets go of.
//! LEDs (Caps Lock) are not forwarded back to the physical keyboard.

use std::collections::BTreeSet;
use std::io;

use ::evdev::uinput::VirtualDevice;
use ::evdev::{AttributeSet, EventType, InputEvent, KeyCode};

use crate::device::{RawKey, VirtualKeyboard};

/// The name of the device, so that the source does not take it for a keyboard to grab.
pub const VIRTUAL_NAME: &str = "rachi-inputd virtual keyboard";

const LAST_KEY: u16 = 255;

pub struct UinputKeyboard {
    device: VirtualDevice,
    down: BTreeSet<u16>,
}

impl UinputKeyboard {
    /// Needs `/dev/uinput`; the error is the daemon's cue to run without grabbing.
    pub fn create() -> io::Result<Self> {
        let mut keys = AttributeSet::<KeyCode>::new();
        (1..=LAST_KEY).for_each(|code| keys.insert(KeyCode(code)));
        let device = VirtualDevice::builder()?
            .name(VIRTUAL_NAME)
            .with_keys(&keys)?
            .build()?;
        Ok(Self {
            device,
            down: BTreeSet::new(),
        })
    }

    fn send(&mut self, code: u16, value: i32) -> io::Result<()> {
        self.device
            .emit(&[InputEvent::new(EventType::KEY.0, code, value)])
    }
}

/// Which codes are down after `key`; a repeat of a held key changes nothing.
pub fn track(down: &mut BTreeSet<u16>, key: RawKey) {
    if key.pressed {
        down.insert(key.code);
    } else {
        down.remove(&key.code);
    }
}

impl VirtualKeyboard for UinputKeyboard {
    fn emit(&mut self, key: RawKey) -> io::Result<()> {
        track(&mut self.down, key);
        self.send(key.code, i32::from(key.pressed))
    }

    fn release_all(&mut self) -> io::Result<()> {
        let held = std::mem::take(&mut self.down);
        held.into_iter().try_for_each(|code| self.send(code, 0))
    }
}

impl Drop for UinputKeyboard {
    fn drop(&mut self) {
        let _ = self.release_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: u16, value: i32) -> RawKey {
        RawKey::from_evdev(code, value).unwrap()
    }

    #[test]
    fn a_key_is_down_from_its_press_until_its_release() {
        let mut down = BTreeSet::new();
        track(&mut down, key(30, 1));
        track(&mut down, key(30, 2));
        track(&mut down, key(42, 1));
        assert_eq!(down.iter().copied().collect::<Vec<_>>(), [30, 42]);
        track(&mut down, key(30, 0));
        assert_eq!(down.iter().copied().collect::<Vec<_>>(), [42]);
    }
}
