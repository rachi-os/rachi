//! What the loop needs of the machine: a stream of device and key events, and a keyboard of its own.

use std::fmt;
use std::io;

use rachi_input_core::{DeviceId, DeviceKey};

/// One key event as evdev reports it: the code and whether it went down. The code is the one thing
/// that must not leave the process, so `Debug` shows nothing of it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RawKey {
    pub code: u16,
    pub pressed: bool,
}

impl RawKey {
    /// `value` is that of `struct input_event`: 0 release, 1 press, 2 auto-repeat (a press that is
    /// already counted). Other values are not key events.
    pub fn from_evdev(code: u16, value: i32) -> Option<Self> {
        match value {
            0 => Some(Self {
                code,
                pressed: false,
            }),
            1 | 2 => Some(Self {
                code,
                pressed: true,
            }),
            _ => None,
        }
    }
}

impl fmt::Debug for RawKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("RawKey(..)")
    }
}

/// What happens on the devices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceEvent {
    Added {
        device: DeviceId,
        key: DeviceKey,
    },
    Removed(DeviceId),
    Key {
        device: DeviceId,
        key: RawKey,
    },
    /// The rules or the consent changed: the loop looks at them now instead of at the next key.
    SettingsChanged,
}

pub trait InputSource {
    /// The next event, waiting for it; `None` when the source is closed for good.
    fn next(&mut self) -> Option<SourceEvent>;

    /// Whether the source holds the devices exclusively. Then the keys do not reach anybody unless
    /// the daemon passes them on through the [`VirtualKeyboard`].
    fn grabs(&self) -> bool {
        false
    }
}

/// The keyboard the daemon types with (uinput).
pub trait VirtualKeyboard {
    fn emit(&mut self, key: RawKey) -> io::Result<()>;

    /// Lets go of every key that was pressed through [`emit`](Self::emit) and not released, so that
    /// none stays down when the keys stop passing through.
    fn release_all(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl VirtualKeyboard for Box<dyn VirtualKeyboard + Send> {
    fn emit(&mut self, key: RawKey) -> io::Result<()> {
        (**self).emit(key)
    }

    fn release_all(&mut self) -> io::Result<()> {
        (**self).release_all()
    }
}

/// The keyboard of a daemon that cannot make one: every key is refused. The loop only emits when
/// the source grabs, and the source then does not (see the README).
pub struct NoKeyboard;

impl VirtualKeyboard for NoKeyboard {
    fn emit(&mut self, _key: RawKey) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "there is no virtual keyboard",
        ))
    }
}
