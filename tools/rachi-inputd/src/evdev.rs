//! The real source: the kernel's event devices, read as plain files.
//!
//! Nothing here needs an ioctl: the identity of a device (`vendor`, `product`, `phys`) and its
//! capabilities are in sysfs, and a key event is a 24-byte record read from `/dev/input/eventN`
//! (64-bit `struct input_event`). Grabbing a device (`EVIOCGRAB`) and making a uinput keyboard do
//! need ioctls, which `rustix` offers only through `unsafe`; the workspace forbids `unsafe`, so the
//! source never grabs ([`InputSource::grabs`] is false) and [`NoKeyboard`](crate::device::NoKeyboard)
//! stands in for the keyboard.
//!
//! A device is opened only while consent is given. The source is not opened by any test.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use rachi_input_core::{DeviceId, DeviceKey};
use rachi_paths::SystemPaths;

use crate::device::{InputSource, RawKey, SourceEvent};
use crate::settings::Settings;

const RESCAN: Duration = Duration::from_secs(1);
const EVENT_SIZE: usize = 24;
const EV_KEY: u16 = 1;
const KEY_LEFTSHIFT: usize = 42;
const KEY_LEFTALT: usize = 56;

/// Whether the `capabilities/key` text of sysfs has both left Shift and left Alt: the words are hex,
/// the most significant first, 64 keys each.
pub fn is_keyboard(capabilities: &str) -> bool {
    let words: Vec<u64> = capabilities
        .split_whitespace()
        .rev()
        .map(|word| u64::from_str_radix(word, 16).unwrap_or(0))
        .collect();
    let has = |key: usize| {
        words
            .get(key / 64)
            .is_some_and(|word| word >> (key % 64) & 1 == 1)
    };
    has(KEY_LEFTSHIFT) && has(KEY_LEFTALT)
}

fn hex(path: &Path) -> Option<u16> {
    u16::from_str_radix(fs::read_to_string(path).ok()?.trim(), 16).ok()
}

/// The identity of `eventN` from its sysfs directory, when it is a keyboard.
pub fn describe(event_dir: &Path) -> Option<DeviceKey> {
    let device = event_dir.join("device");
    let capabilities = fs::read_to_string(device.join("capabilities/key")).ok()?;
    if !is_keyboard(&capabilities) {
        return None;
    }
    let phys = fs::read_to_string(device.join("phys"))
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    Some(DeviceKey::new(
        hex(&device.join("id/vendor"))?,
        hex(&device.join("id/product"))?,
        phys.as_deref(),
    ))
}

struct Scanner {
    paths: SystemPaths,
    settings: Arc<Settings>,
    events: Sender<SourceEvent>,
    open: Arc<Mutex<HashSet<String>>>,
    next_id: u32,
}

impl Scanner {
    fn run(mut self) {
        loop {
            if self.settings.snapshot().consent {
                self.scan();
            }
            thread::sleep(RESCAN);
        }
    }

    fn scan(&mut self) {
        let Ok(entries) = fs::read_dir(self.paths.input_class_dir()) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let known = self
                .open
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&name);
            if !name.starts_with("event") || known {
                continue;
            }
            let Some(key) = describe(&entry.path()) else {
                continue;
            };
            let Ok(file) = File::open(self.paths.input_devices_dir().join(&name)) else {
                continue;
            };
            self.next_id += 1;
            let device = DeviceId(self.next_id);
            self.open
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(name.clone());
            if self
                .events
                .send(SourceEvent::Added { device, key })
                .is_err()
            {
                return;
            }
            let events = self.events.clone();
            let open = Arc::clone(&self.open);
            thread::spawn(move || {
                read_keys(file, device, &events);
                open.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&name);
                let _ = events.send(SourceEvent::Removed(device));
            });
        }
    }
}

/// Reads records until the device goes away.
fn read_keys(mut file: File, device: DeviceId, events: &Sender<SourceEvent>) {
    let mut record = [0_u8; EVENT_SIZE];
    while file.read_exact(&mut record).is_ok() {
        let kind = u16::from_ne_bytes([record[16], record[17]]);
        let code = u16::from_ne_bytes([record[18], record[19]]);
        let value = i32::from_ne_bytes([record[20], record[21], record[22], record[23]]);
        if kind != EV_KEY {
            continue;
        }
        if let Some(key) = RawKey::from_evdev(code, value)
            && events.send(SourceEvent::Key { device, key }).is_err()
        {
            return;
        }
    }
}

pub struct EvdevSource {
    events: Receiver<SourceEvent>,
}

impl EvdevSource {
    /// Starts the thread that looks for keyboards every second, once consent is given.
    pub fn start(paths: SystemPaths, settings: Arc<Settings>) -> Self {
        let (sender, events) = mpsc::channel();
        let scanner = Scanner {
            paths,
            settings,
            events: sender,
            open: Arc::default(),
            next_id: 0,
        };
        thread::spawn(move || scanner.run());
        Self { events }
    }
}

impl InputSource for EvdevSource {
    fn next(&mut self) -> Option<SourceEvent> {
        self.events.recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyboard_has_left_shift_and_left_alt() {
        assert!(is_keyboard(
            "402000000 3803078f800d001 feffffdfffefffff fffffffffffffffe"
        ));
        assert!(!is_keyboard("0"));
        assert!(!is_keyboard("10000 0 0 0"));
    }

    #[test]
    fn a_device_is_described_from_a_fake_sysfs() {
        let root = tempfile::tempdir().unwrap();
        let device = root.path().join("event3/device");
        fs::create_dir_all(device.join("id")).unwrap();
        fs::create_dir_all(device.join("capabilities")).unwrap();
        fs::write(device.join("id/vendor"), "046d\n").unwrap();
        fs::write(device.join("id/product"), "c52b\n").unwrap();
        fs::write(device.join("phys"), "usb-0000:00:14.0-2/input0\n").unwrap();
        fs::write(device.join("capabilities/key"), "ffffffffffffffff\n").unwrap();
        let key = describe(&root.path().join("event3")).unwrap();
        assert_eq!(
            key,
            DeviceKey::new(0x046d, 0xc52b, Some("usb-0000:00:14.0-2/input0"))
        );
    }
}
