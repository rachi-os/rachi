//! The loop: devices and keys in, the active layout out.
//!
//! Before consent (19.2) devices are only counted (their `vendor:product`, which is not what a
//! person types) and no key is looked at. The journal gets lines about devices and layouts, never
//! about keys.

use std::collections::HashMap;
use std::sync::Arc;

use rachi_input_core::{ChordAction, ChordSwitch, DeviceId, DeviceKey, DeviceLayouts};

use crate::device::{InputSource, SourceEvent, VirtualKeyboard};
use crate::keys::chord_event;
use crate::settings::{Settings, Snapshot};

/// The layout when no keyboard has a rule.
pub const DEFAULT_LAYOUT: &str = "us";

/// Where the daemon says what it does.
pub trait Journal: Send + Sync {
    fn note(&self, line: &str);
}

/// Where the active layout goes (the `input.layout` topic).
pub trait LayoutSink: Send + Sync {
    fn layout_changed(&self, layout: &str);
}

pub struct Engine<Source, Keyboard> {
    source: Source,
    keyboard: Keyboard,
    settings: Arc<Settings>,
    sink: Arc<dyn LayoutSink>,
    journal: Arc<dyn Journal>,
    seen: Snapshot,
    layouts: DeviceLayouts,
    devices: HashMap<DeviceId, DeviceKey>,
    chords: HashMap<DeviceId, ChordSwitch>,
    published: String,
}

impl<Source: InputSource, Keyboard: VirtualKeyboard> Engine<Source, Keyboard> {
    pub fn new(
        source: Source,
        keyboard: Keyboard,
        settings: Arc<Settings>,
        sink: Arc<dyn LayoutSink>,
        journal: Arc<dyn Journal>,
    ) -> Self {
        let seen = settings.snapshot();
        let layouts = DeviceLayouts::new(seen.config.clone(), DEFAULT_LAYOUT);
        Self {
            source,
            keyboard,
            settings,
            sink,
            journal,
            seen,
            layouts,
            devices: HashMap::new(),
            chords: HashMap::new(),
            published: DEFAULT_LAYOUT.to_owned(),
        }
    }

    /// Serves the source until it ends.
    pub fn run(&mut self) {
        while let Some(event) = self.source.next() {
            self.handle(event);
        }
    }

    fn handle(&mut self, event: SourceEvent) {
        self.follow_settings();
        match event {
            SourceEvent::Added { device, key } => {
                self.journal
                    .note(&format!("keyboard {}:{} appeared", key.vendor, key.product));
                self.layouts.add_device(device, &key);
                self.devices.insert(device, key);
                self.chords.insert(device, ChordSwitch::new());
            }
            SourceEvent::Removed(device) => {
                self.layouts.remove_device(device);
                self.devices.remove(&device);
                self.chords.remove(&device);
            }
            SourceEvent::SettingsChanged => {}
            SourceEvent::Key { device, key } => {
                if self.source.grabs() && self.keyboard.emit(key).is_err() {
                    self.journal.note("a key could not be passed on");
                }
                if !self.seen.consent {
                    return;
                }
                self.layouts.activate(device);
                let fired = self
                    .chords
                    .get_mut(&device)
                    .and_then(|chord| chord.feed(chord_event(key)));
                if fired == Some(ChordAction::SwitchLayout) {
                    self.layouts.switch(device);
                }
            }
        }
        self.publish_if_changed();
    }

    /// New rules or a change of consent: the devices are taken in again under the new rules.
    fn follow_settings(&mut self) {
        let now = self.settings.snapshot();
        if now.generation == self.seen.generation {
            return;
        }
        self.layouts = DeviceLayouts::new(now.config.clone(), DEFAULT_LAYOUT);
        let mut ordered: Vec<_> = self.devices.iter().collect();
        ordered.sort_by_key(|(device, _)| device.0);
        for (device, key) in ordered {
            self.layouts.add_device(*device, key);
        }
        self.chords
            .values_mut()
            .for_each(|chord| *chord = ChordSwitch::new());
        if self.seen.consent && !now.consent && self.keyboard.release_all().is_err() {
            self.journal.note("the held keys could not be released");
        }
        self.journal.note(if now.consent {
            "the rules or the consent changed: consent is given"
        } else {
            "the rules or the consent changed: no consent"
        });
        self.seen = now;
    }

    fn publish_if_changed(&mut self) {
        let active = self.layouts.active_layout();
        if active != self.published {
            self.published = active.to_owned();
            self.journal.note(&format!("layout {active}"));
            self.sink.layout_changed(active);
        }
    }
}
