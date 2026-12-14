//! The real source: the kernel's event devices.
//!
//! The identity of a device (`vendor`, `product`, `phys`, name) and its capabilities are read from
//! sysfs; the events come from `/dev/input/eventN` through the `evdev` crate (safe Rust, no C
//! library), which also does the `EVIOCGRAB`. Our own code has no `unsafe`.
//!
//! A device is opened only while consent is given. With a virtual keyboard to type on, each device
//! is grabbed: the keys reach nobody but the daemon, which passes them on through the
//! [`VirtualKeyboard`](crate::device::VirtualKeyboard). The reader polls every 200 ms and, when
//! consent was withdrawn, releases the device and stops (`Removed`); the scanner takes it again
//! only under a new consent. A device that cannot be grabbed is left alone, so the keyboard keeps
//! working without a layout switch. The virtual keyboard of the daemon itself is never taken.
//! The source is not opened by any test.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use ::evdev::EventType;
use ::evdev::raw_stream::RawDevice;
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use rachi_input_core::{DeviceId, DeviceKey};
use rachi_paths::SystemPaths;

use crate::device::{InputSource, RawKey, SourceEvent};
use crate::engine::Journal;
use crate::settings::Settings;
use crate::uinput::VIRTUAL_NAME;

const RESCAN: Duration = Duration::from_secs(1);
const POLL_MILLIS: i64 = 200;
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
    let name = fs::read_to_string(device.join("name")).unwrap_or_default();
    if name.trim() == VIRTUAL_NAME {
        return None;
    }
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
    journal: Arc<dyn Journal>,
    events: Sender<SourceEvent>,
    open: Arc<Mutex<HashSet<String>>>,
    grab: bool,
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

    fn is_open(&self, name: &str) -> bool {
        self.open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(name)
    }

    /// The device opened, and grabbed when the daemon types for it; `None` leaves it alone.
    fn take(&self, name: &str) -> Option<RawDevice> {
        let mut device = RawDevice::open(self.paths.input_devices_dir().join(name)).ok()?;
        if self.grab && device.grab().is_err() {
            self.journal.note("a keyboard could not be taken over");
            return None;
        }
        Some(device)
    }

    fn scan(&mut self) {
        let Ok(entries) = fs::read_dir(self.paths.input_class_dir()) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("event") || self.is_open(&name) {
                continue;
            }
            let Some(key) = describe(&entry.path()) else {
                continue;
            };
            let Some(device) = self.take(&name) else {
                continue;
            };
            self.next_id += 1;
            let id = DeviceId(self.next_id);
            self.open
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(name.clone());
            if self
                .events
                .send(SourceEvent::Added { device: id, key })
                .is_err()
            {
                return;
            }
            let reader = Reader {
                device,
                id,
                settings: Arc::clone(&self.settings),
                events: self.events.clone(),
                grabbed: self.grab,
            };
            let open = Arc::clone(&self.open);
            let events = self.events.clone();
            thread::spawn(move || {
                reader.run();
                open.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&name);
                let _ = events.send(SourceEvent::Removed(id));
            });
        }
    }
}

struct Reader {
    device: RawDevice,
    id: DeviceId,
    settings: Arc<Settings>,
    events: Sender<SourceEvent>,
    grabbed: bool,
}

impl Reader {
    /// Reads until the device goes away or the consent is withdrawn (then it is let go of).
    fn run(mut self) {
        let patience = Timespec {
            tv_sec: 0,
            tv_nsec: POLL_MILLIS * 1_000_000,
        };
        loop {
            if !self.settings.snapshot().consent {
                if self.grabbed {
                    let _ = self.device.ungrab();
                }
                return;
            }
            let mut watched = [PollFd::new(&self.device, PollFlags::IN)];
            match poll(&mut watched, Some(&patience)) {
                Ok(0) => continue,
                Ok(_) => {}
                Err(rustix::io::Errno::INTR) => continue,
                Err(_) => return,
            }
            if !self.forward() {
                return;
            }
        }
    }

    /// One read of whatever the kernel has; `false` when the device or the loop is gone.
    fn forward(&mut self) -> bool {
        let Ok(batch) = self.device.fetch_events() else {
            return false;
        };
        for event in batch {
            if event.event_type() != EventType::KEY {
                continue;
            }
            if let Some(key) = RawKey::from_evdev(event.code(), event.value())
                && self
                    .events
                    .send(SourceEvent::Key {
                        device: self.id,
                        key,
                    })
                    .is_err()
            {
                return false;
            }
        }
        true
    }
}

pub struct EvdevSource {
    events: Receiver<SourceEvent>,
    grab: bool,
}

impl EvdevSource {
    /// Starts the thread that looks for keyboards every second, once consent is given. With `grab`
    /// every keyboard is taken over (the daemon then has a virtual keyboard to pass the keys on).
    /// A change of rules or consent wakes the loop through the same channel.
    pub fn start(
        paths: SystemPaths,
        settings: Arc<Settings>,
        journal: Arc<dyn Journal>,
        grab: bool,
    ) -> Self {
        let (sender, events) = mpsc::channel();
        let waker = Mutex::new(sender.clone());
        settings.on_change(Box::new(move || {
            let _ = waker
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(SourceEvent::SettingsChanged);
        }));
        let scanner = Scanner {
            paths,
            settings,
            journal,
            events: sender,
            open: Arc::default(),
            grab,
            next_id: 0,
        };
        thread::spawn(move || scanner.run());
        Self { events, grab }
    }
}

impl InputSource for EvdevSource {
    fn next(&mut self) -> Option<SourceEvent> {
        self.events.recv().ok()
    }

    fn grabs(&self) -> bool {
        self.grab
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
