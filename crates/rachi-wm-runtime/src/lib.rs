//! What `rachi-wmd` and `rachi-layoutd` share: which compositor stands
//! behind a daemon (`choice`, `selection`) and how it outlives the loss of
//! the compositor (`relay`).

pub mod choice;
pub mod layout;
pub mod relay;
pub mod selection;
