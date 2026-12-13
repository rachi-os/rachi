//! The bridge between niri and `rachi-wm`: the only code of the repository
//! under the GPL (it links `niri-ipc`). Nothing depends on this crate.

pub mod actions;
pub mod compositor;
pub mod events;
#[cfg(feature = "testing")]
pub mod fake;
pub mod feed;
pub mod map;
pub mod server;
pub mod socket;
pub mod validate;

pub use compositor::NiriCompositor;
pub use socket::NiriSocket;
