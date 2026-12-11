//! A start of the system, from the initramfs to its confirmation.
//!
//! In the initramfs a start is counted; when the system had its tries, or
//! when the menu entry asks for it, a snapshot takes the place of the root.
//! In the system the counter is put back once the start is confirmed.

pub mod bless;
pub mod counting;
pub mod initrd;
pub mod last_image;
pub mod replace;
pub mod watchdog;
