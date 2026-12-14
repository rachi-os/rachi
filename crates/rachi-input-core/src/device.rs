use crate::{InputConfig, Keyboard, UsbId};

/// What evdev tells about a keyboard: `id.vendor`, `id.product` and the `phys` path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceKey {
    pub vendor: UsbId,
    pub product: UsbId,
    pub phys: Option<String>,
}

impl DeviceKey {
    pub fn new(vendor: u16, product: u16, phys: Option<&str>) -> Self {
        Self {
            vendor: UsbId(vendor),
            product: UsbId(product),
            phys: phys.map(str::to_owned),
        }
    }
}

impl InputConfig {
    /// The rule of a device: an entry with its exact `phys` wins over the entry of its
    /// `vendor:product` alone.
    pub fn match_device(&self, key: &DeviceKey) -> Option<&Keyboard> {
        let same_model = |keyboard: &&Keyboard| {
            keyboard.matcher.vendor == key.vendor && keyboard.matcher.product == key.product
        };
        let exact =
            self.keyboards.iter().filter(same_model).find(|keyboard| {
                keyboard.matcher.phys.is_some() && keyboard.matcher.phys == key.phys
            });
        exact.or_else(|| {
            self.keyboards
                .iter()
                .filter(same_model)
                .find(|keyboard| keyboard.matcher.phys.is_none())
        })
    }
}
