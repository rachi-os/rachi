#![allow(dead_code)]

//! The machine, pretended: a scripted source and a keyboard and a recorder that remember everything.

use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex};

use rachi_input_core::{DeviceId, DeviceKey};
use rachi_inputd::device::{InputSource, RawKey, SourceEvent, VirtualKeyboard};
use rachi_inputd::engine::{Journal, LayoutSink};

pub struct ScriptedSource {
    events: VecDeque<SourceEvent>,
    grabs: bool,
}

impl ScriptedSource {
    pub fn new(events: Vec<SourceEvent>) -> Self {
        Self {
            events: events.into(),
            grabs: false,
        }
    }

    pub fn grabbing(mut self) -> Self {
        self.grabs = true;
        self
    }
}

impl InputSource for ScriptedSource {
    fn next(&mut self) -> Option<SourceEvent> {
        self.events.pop_front()
    }

    fn grabs(&self) -> bool {
        self.grabs
    }
}

#[derive(Clone, Default)]
pub struct RecordingKeyboard(pub Arc<Mutex<Vec<RawKey>>>);

impl VirtualKeyboard for RecordingKeyboard {
    fn emit(&mut self, key: RawKey) -> io::Result<()> {
        self.0.lock().unwrap().push(key);
        Ok(())
    }
}

/// Journal and layout sink in one: what the engine said and which layouts it announced.
#[derive(Default)]
pub struct Recorder {
    pub lines: Mutex<Vec<String>>,
    pub layouts: Mutex<Vec<String>>,
}

impl Journal for Recorder {
    fn note(&self, line: &str) {
        self.lines.lock().unwrap().push(line.to_owned());
    }
}

impl LayoutSink for Recorder {
    fn layout_changed(&self, layout: &str) {
        self.layouts.lock().unwrap().push(layout.to_owned());
    }
}

pub fn added(device: u32, vendor: u16, product: u16) -> SourceEvent {
    SourceEvent::Added {
        device: DeviceId(device),
        key: DeviceKey::new(vendor, product, None),
    }
}

pub fn key(device: u32, code: u16, value: i32) -> SourceEvent {
    SourceEvent::Key {
        device: DeviceId(device),
        key: RawKey::from_evdev(code, value).unwrap(),
    }
}

/// The chord as the kernel sends it: Alt down, Shift down, Alt up, Shift up.
pub fn alt_shift(device: u32) -> Vec<SourceEvent> {
    vec![
        key(device, 56, 1),
        key(device, 42, 1),
        key(device, 56, 0),
        key(device, 42, 0),
    ]
}
