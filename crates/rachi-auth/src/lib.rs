//! The password protocol between `rachi-lock` and the child that checks it (22.2, ADR-0042 p. 4).
//!
//! The parent hands the child one end of an anonymous `socketpair` as its standard input; no
//! named socket, file, argument or environment variable ever carries a password. A request is
//! one frame holding the password, the answer is one frame holding one byte: yes or no.

pub mod backend;
pub mod frame;
pub mod server;
pub mod verifier;

pub use backend::Backend;
pub use frame::{FrameError, MAX_FRAME_BYTES};
pub use server::serve;
pub use verifier::Verifier;
pub use zeroize::Zeroizing;
