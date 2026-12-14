//! `rachi-inputd`: a layout per physical keyboard (19.2).
//!
//! The daemon reads key events from the kernel only to find the `Alt+Shift` chord; a key that is
//! not one of the four modifiers is never looked at again ([`keys`]). Nothing a person types is
//! logged, kept or published. The devices sit behind [`device::InputSource`] and
//! [`device::VirtualKeyboard`], so the loop ([`engine`]) runs on fakes in tests.

pub mod device;
pub mod engine;
pub mod evdev;
pub mod keys;
pub mod layout_topic;
pub mod service;
pub mod settings;
pub mod uinput;
