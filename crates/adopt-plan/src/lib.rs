//! From "what is on this machine" to "what `rachi adopt` would do".
//!
//! An Arch system someone else installed becomes RachiOS in place: no
//! repartitioning, no re-encryption, and their boot loader stays unless the boot
//! partition allows ours ([`decide`]). This crate
//! is the first half of that, as data. [`probe`] reads the facts through the
//! host; [`plan`] is a pure function from the facts and what is wanted to an
//! [`AdoptPlan`]: a refusal with a stable id, or the packages, the files, the
//! guarantees that hold and do not hold, and a closed list of steps. The list
//! has no step that partitions, formats or encrypts, so a plan cannot ask for
//! one; the only steps that touch the boot loader are the takeover steps, and
//! they appear only when [`decide`] says `Takeover`.

mod build;
mod facts;
mod guarantees;
mod probe;
mod takeover;
mod types;
mod wanted;

pub use build::plan;
pub use facts::{
    AdoptFacts, Bootloader, BootloaderFacts, EspFacts, Firmware, OsRelease, RootFacts,
    RootFilesystem,
};
pub use guarantees::OUR_SUBVOLUMES;
pub use probe::probe;
pub use takeover::{BootDecision, FREE_BYTES_NEEDED, decide, takeover_packages};
pub use types::{AdoptPlan, AdoptStep, Guarantee, GuaranteeId, Refusal, RefusalId, SnapshotKind};
pub use wanted::AdoptWanted;
