use std::collections::HashMap;

use crate::{DeviceKey, InputConfig};

/// A device the daemon has opened; the daemon chooses the number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceId(pub u32);

struct Selection {
    layouts: Vec<String>,
    index: usize,
}

impl Selection {
    fn current(&self) -> &str {
        &self.layouts[self.index]
    }
}

/// The layout of each connected keyboard (19.2): its `[[keyboard]]` entry's list, else the default.
/// The active layout is the one of the device that typed last; removing a device drops its state.
pub struct DeviceLayouts {
    config: InputConfig,
    default_layout: String,
    devices: HashMap<DeviceId, Selection>,
    active: Option<DeviceId>,
}

impl DeviceLayouts {
    pub fn new(config: InputConfig, default_layout: &str) -> Self {
        Self {
            config,
            default_layout: default_layout.to_owned(),
            devices: HashMap::new(),
            active: None,
        }
    }

    /// A device appeared: it starts on the first layout of its entry (the default when none
    /// matches) and becomes the active one. Returns the active layout.
    pub fn add_device(&mut self, device: DeviceId, key: &DeviceKey) -> &str {
        let layouts = self
            .config
            .match_device(key)
            .map(|keyboard| keyboard.layouts.clone())
            .filter(|layouts| !layouts.is_empty())
            .unwrap_or_else(|| vec![self.default_layout.clone()]);
        self.devices.insert(device, Selection { layouts, index: 0 });
        self.active = Some(device);
        self.active_layout()
    }

    /// The device typed: its layout becomes the active one. Unknown devices are ignored.
    pub fn activate(&mut self, device: DeviceId) -> &str {
        if self.devices.contains_key(&device) {
            self.active = Some(device);
        }
        self.active_layout()
    }

    /// `SwitchLayout` on a device: the next layout of its own list, wrapping. Returns the active layout.
    pub fn switch(&mut self, device: DeviceId) -> &str {
        if let Some(selection) = self.devices.get_mut(&device) {
            selection.index = (selection.index + 1) % selection.layouts.len();
            self.active = Some(device);
        }
        self.active_layout()
    }

    /// The device is gone: its state is dropped; when it was the active one the default returns.
    pub fn remove_device(&mut self, device: DeviceId) -> &str {
        self.devices.remove(&device);
        if self.active == Some(device) {
            self.active = None;
        }
        self.active_layout()
    }

    pub fn active_layout(&self) -> &str {
        self.active
            .and_then(|device| self.devices.get(&device))
            .map_or(self.default_layout.as_str(), Selection::current)
    }
}
