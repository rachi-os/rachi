//! The steps of the bootloader takeover (spec 02.6, ADR-0050): Limine, a
//! unified image, the boot counter and the last good entry go onto the boot
//! partition of a machine someone else installed, beside their loader. Their
//! files are never written: a file of ours that would land on a name that is
//! taken stops the step before anything is journaled or changed.
//!
//! Every path comes from the boot partition's mount in the plan
//! (`InstallLimine { esp_mount }`), because an adopted machine often has it
//! at `/boot`, not `/efi`.

mod boot_state;
mod counter;
mod image;
mod keep;
mod limine;
mod order;
pub(crate) mod reverse;

use std::path::{Path, PathBuf};

use adopt_plan::AdoptStep;
use rachi_host::{Host, HostError};
use serde_json::json;

use crate::aside::missing_parents;
use crate::error::{ApplyError, Result};
use crate::step_run::StepRun;

pub(crate) use counter::run as enable_boot_counter;
pub(crate) use image::{build_uki, write_last_good_entry};
pub(crate) use keep::run as keep_their_loader_entry;
pub(crate) use limine::run as install_limine;
pub(crate) use order::run as put_ours_first;

/// How the firmware's menu calls our entry. An entry that was there before
/// the run and carries the same label is not ours; the record says which
/// entries were there.
pub(crate) const BOOT_LABEL: &str = "RachiOS";

/// Where the boot partition is mounted, as the plan says; the steps after
/// `install_limine` carry no mount of their own.
pub(crate) fn esp_root(steps: &[AdoptStep]) -> Result<PathBuf> {
    steps
        .iter()
        .find_map(|step| match step {
            AdoptStep::InstallLimine { esp_mount } => Some(PathBuf::from(esp_mount)),
            _ => None,
        })
        .ok_or_else(|| ApplyError::Record("the plan has no `install_limine` step".to_owned()))
}

pub(crate) fn failure(operation: &str, cause: impl std::fmt::Display) -> ApplyError {
    HostError::new(operation, cause).into()
}

/// Stops when `path` is taken: ours never lands on a file that was there.
pub(crate) fn refuse_taken(host: &mut dyn Host, path: &Path) -> Result<()> {
    if host.exists(path)? {
        return Err(failure(
            "take over the boot partition",
            format!("{} is there already and is not ours", path.display()),
        ));
    }
    Ok(())
}

/// Journals a file that does not exist yet and is about to be written. With
/// `esp` the directories above it that are missing are recorded too, so undo
/// removes them while empty.
pub(crate) fn journal_new_file(
    host: &mut dyn Host,
    run: &StepRun<'_>,
    path: &Path,
    directories_below: Option<&Path>,
) -> Result<()> {
    let made = match directories_below {
        Some(esp) => missing_parents(host, path, Some(esp))?,
        None => Vec::new(),
    };
    run.progress(
        host,
        json!({ "written_file": {
            "path": path.to_string_lossy(), "existed": false, "made_directories": made,
        } }),
    )
}
