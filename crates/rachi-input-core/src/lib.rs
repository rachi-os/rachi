//! The per-device keyboard rules of `input.toml` (19.2, «Раскладка на физическую клавиатуру»).
//!
//! The crate takes text from the caller and never reads a path of its own: where the file lives
//! waits for owner decision 8 (see the README).

mod chord;
mod device;
mod error;
mod layouts;
mod model;
mod names;
mod validate;

pub use chord::{ChordAction, ChordSwitch, KeyCode, KeyEvent};
pub use device::DeviceKey;
pub use error::Error;
pub use layouts::{DeviceId, DeviceLayouts};
pub use model::{InputConfig, Keyboard, KeyboardMatch, UsbId};

/// What `rachi schema input` prints.
pub fn schema() -> serde_json::Value {
    rachi_agent::output_schema::<InputConfig>()
}
