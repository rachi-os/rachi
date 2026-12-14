//! `update`, `rollback` and `uninstall` of an installed plugin (05.3), the library part.
//!
//! All three are a sequence of renames and one receipt write inside the plugin directory and the
//! receipts directory, with the revision raised last. Every step is undone in reverse order when
//! a later one fails, so the plugin is as it was. Nothing is deleted before the revision is
//! raised: what is replaced is first moved aside.
//!
//! **Where a rollback finds the old version.** An update moves the files and the receipt it
//! replaces to [`Layout::previous_dir`] / [`Layout::previous_receipt`] (hidden, next to the
//! install) and keeps them until the next update replaces them. A rollback swaps current and
//! previous, so a second rollback goes forward again. An uninstall removes both.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::install::{InstallError, Layout, Step, copy_planned, plan, preflight};
use crate::receipt::{self, Receipt, ReceiptState};
use crate::revision;

/// What a change did, or with a dry run would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub id: String,
    /// The version in place afterwards; none after an uninstall.
    pub version: Option<String>,
    /// The version that was replaced or removed; none when nothing was.
    pub replaced: Option<String>,
    /// False: the plugin already was in the asked state and nothing was written.
    pub changed: bool,
}

/// One thing done that a failure takes back.
enum Done {
    Moved { from: PathBuf, to: PathBuf },
    Created(PathBuf),
}

/// The steps taken so far, in order.
struct Undo<'step> {
    done: Vec<Done>,
    checkpoint: &'step mut dyn FnMut(Step) -> io::Result<()>,
    current: Step,
}

impl<'step> Undo<'step> {
    fn new(checkpoint: &'step mut dyn FnMut(Step) -> io::Result<()>) -> Self {
        Self {
            done: Vec::new(),
            checkpoint,
            current: Step::Journal,
        }
    }

    fn reach(&mut self, step: Step) -> io::Result<()> {
        self.current = step;
        (self.checkpoint)(step)
    }

    fn mv(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)?;
        self.done.push(Done::Moved {
            from: from.to_owned(),
            to: to.to_owned(),
        });
        Ok(())
    }

    fn created(&mut self, path: &Path) {
        self.done.push(Done::Created(path.to_owned()));
    }

    fn undo(&mut self) -> io::Result<()> {
        while let Some(step) = self.done.pop() {
            match step {
                Done::Moved { from, to } => fs::rename(to, from)?,
                Done::Created(path) => remove_any(&path)?,
            }
        }
        Ok(())
    }

    fn finish(mut self, id: &str, outcome: io::Result<Changed>) -> Result<Changed, InstallError> {
        let step = self.current;
        match outcome {
            Ok(changed) => Ok(changed),
            Err(cause) => match self.undo() {
                Ok(()) => Err(InstallError::Failed {
                    id: id.to_owned(),
                    step,
                    cause,
                }),
                Err(rollback) => Err(InstallError::RollbackFailed {
                    id: id.to_owned(),
                    step,
                    cause,
                    rollback,
                }),
            },
        }
    }
}

fn remove_any(path: &Path) -> io::Result<()> {
    let result = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(cause) => Err(cause),
    };
    match result {
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// The receipt and the directory of an installed plugin, or `NotInstalled`.
fn installed(layout: &Layout, id: &str) -> Result<Receipt, InstallError> {
    match receipt::read(&layout.receipts_dir, id) {
        ReceiptState::Valid(found) if layout.plugins_dir.join(id).is_dir() => Ok(found),
        _ => Err(InstallError::NotInstalled(id.to_owned())),
    }
}

fn previous_receipt(layout: &Layout, id: &str) -> Option<Receipt> {
    let text = fs::read_to_string(layout.previous_receipt(id)).ok()?;
    Receipt::parse(&text)
        .ok()
        .filter(|found| found.id == id && layout.previous_dir(id).is_dir())
}

fn side(layout: &Layout, id: &str, name: &str) -> (PathBuf, PathBuf) {
    (
        layout.plugins_dir.join(format!(".{id}.{name}")),
        layout.receipts_dir.join(format!(".{id}.{name}.json")),
    )
}

/// The checks of an install, writing nothing; `source` must already have passed `check_source`.
pub fn check_install(source: &Path, layout: &Layout) -> Result<Changed, InstallError> {
    let plan = preflight(source, layout)?;
    Ok(Changed {
        id: plan.manifest.id,
        version: Some(plan.manifest.version),
        replaced: None,
        changed: true,
    })
}

/// The checks of an update, writing nothing. The source must already have passed `check_source`.
pub fn check_update(source: &Path, layout: &Layout) -> Result<Changed, InstallError> {
    let plan = plan(source)?;
    let id = plan.manifest.id;
    let current = installed(layout, &id)?;
    let changed = current.version != plan.manifest.version;
    Ok(Changed {
        id,
        version: Some(plan.manifest.version),
        replaced: changed.then_some(current.version),
        changed,
    })
}

/// Replaces the installed plugin by the one in `source`, keeping the old files for a rollback.
pub fn update(source: &Path, layout: &Layout) -> Result<Changed, InstallError> {
    update_with(source, layout, &mut |_| Ok(()))
}

/// [`update`] with a hook called before every step, as [`crate::install::install_with`].
pub fn update_with(
    source: &Path,
    layout: &Layout,
    checkpoint: &mut dyn FnMut(Step) -> io::Result<()>,
) -> Result<Changed, InstallError> {
    let plan = plan(source)?;
    let id = plan.manifest.id.clone();
    let current = installed(layout, &id)?;
    if current.version == plan.manifest.version {
        return Ok(Changed {
            id,
            version: Some(current.version.clone()),
            replaced: None,
            changed: false,
        });
    }
    let mut undo = Undo::new(checkpoint);
    let outcome = (|| {
        let staging = layout.staging_path(&id);
        remove_any(&staging)?;
        undo.created(&staging);
        fs::create_dir_all(&layout.plugins_dir)?;
        fs::create_dir(&staging)?;
        copy_planned(source, &plan, &staging, &mut |index| {
            undo.reach(Step::Stage(index))
        })?;
        let fresh = Receipt::of_directory(
            &id,
            &plan.manifest.version,
            &staging,
            plan.manifest.kinds.clone(),
        )?;
        undo.reach(Step::Promote)?;
        let (dropped_dir, dropped_receipt) = side(layout, &id, "dropped");
        let (previous_dir, previous_receipt) =
            (layout.previous_dir(&id), layout.previous_receipt(&id));
        if exists(&previous_dir) {
            undo.mv(&previous_dir, &dropped_dir)?;
        }
        if exists(&previous_receipt) {
            undo.mv(&previous_receipt, &dropped_receipt)?;
        }
        let plugin_dir = layout.plugins_dir.join(&id);
        let receipt_file = receipt::path_of(&layout.receipts_dir, &id);
        undo.mv(&plugin_dir, &previous_dir)?;
        undo.mv(&receipt_file, &previous_receipt)?;
        undo.mv(&staging, &plugin_dir)?;
        undo.reach(Step::Receipt)?;
        undo.created(&receipt_file);
        receipt::write(&layout.receipts_dir, &fresh)?;
        undo.reach(Step::Revision)?;
        revision::bump(&layout.revision_file).map_err(io::Error::other)?;
        undo.reach(Step::Commit)?;
        remove_any(&dropped_dir)?;
        remove_any(&dropped_receipt)?;
        Ok(Changed {
            id: id.clone(),
            version: Some(fresh.version),
            replaced: Some(current.version.clone()),
            changed: true,
        })
    })();
    undo.finish(&id, outcome)
}

/// The checks of a rollback, writing nothing.
pub fn check_rollback(id: &str, layout: &Layout) -> Result<Changed, InstallError> {
    let current = installed(layout, id)?;
    let previous =
        previous_receipt(layout, id).ok_or_else(|| InstallError::NoPrevious(id.to_owned()))?;
    Ok(Changed {
        id: id.to_owned(),
        version: Some(previous.version),
        replaced: Some(current.version),
        changed: true,
    })
}

/// Puts the kept version back and keeps the one it replaces in its place.
pub fn rollback(id: &str, layout: &Layout) -> Result<Changed, InstallError> {
    rollback_with(id, layout, &mut |_| Ok(()))
}

pub fn rollback_with(
    id: &str,
    layout: &Layout,
    checkpoint: &mut dyn FnMut(Step) -> io::Result<()>,
) -> Result<Changed, InstallError> {
    let outcome = check_rollback(id, layout)?;
    let mut undo = Undo::new(checkpoint);
    let result = (|| {
        let (swap_dir, swap_receipt) = side(layout, id, "swapping");
        let plugin_dir = layout.plugins_dir.join(id);
        let receipt_file = receipt::path_of(&layout.receipts_dir, id);
        let (previous_dir, previous_receipt) =
            (layout.previous_dir(id), layout.previous_receipt(id));
        undo.reach(Step::Promote)?;
        undo.mv(&plugin_dir, &swap_dir)?;
        undo.mv(&receipt_file, &swap_receipt)?;
        undo.mv(&previous_dir, &plugin_dir)?;
        undo.mv(&previous_receipt, &receipt_file)?;
        undo.mv(&swap_dir, &previous_dir)?;
        undo.mv(&swap_receipt, &previous_receipt)?;
        undo.reach(Step::Revision)?;
        revision::bump(&layout.revision_file).map_err(io::Error::other)?;
        Ok(outcome.clone())
    })();
    undo.finish(id, result)
}

/// The checks of an uninstall, writing nothing: the plugin must be installed and its directory
/// must hold only what the receipt lists (05.3: only listed files are removed).
pub fn check_uninstall(id: &str, layout: &Layout) -> Result<Changed, InstallError> {
    let current = installed(layout, id)?;
    let on_disk = receipt::list_files(&layout.plugins_dir.join(id))
        .map_err(|cause| InstallError::SourceInvalid(format!("{id}: {cause}")))?;
    let unlisted: Vec<String> = on_disk
        .into_iter()
        .filter(|path| !current.files.iter().any(|entry| &entry.path == path))
        .collect();
    if !unlisted.is_empty() {
        return Err(InstallError::UnlistedFiles {
            id: id.to_owned(),
            files: unlisted,
        });
    }
    Ok(Changed {
        id: id.to_owned(),
        version: None,
        replaced: Some(current.version),
        changed: true,
    })
}

/// Removes the plugin, its receipt and the version kept for a rollback.
pub fn uninstall(id: &str, layout: &Layout) -> Result<Changed, InstallError> {
    uninstall_with(id, layout, &mut |_| Ok(()))
}

pub fn uninstall_with(
    id: &str,
    layout: &Layout,
    checkpoint: &mut dyn FnMut(Step) -> io::Result<()>,
) -> Result<Changed, InstallError> {
    let outcome = check_uninstall(id, layout)?;
    let mut undo = Undo::new(checkpoint);
    let result = (|| {
        let (removing_dir, removing_receipt) = side(layout, id, "removing");
        let (dropped_dir, dropped_receipt) = side(layout, id, "dropped");
        let (previous_dir, previous_receipt) =
            (layout.previous_dir(id), layout.previous_receipt(id));
        undo.reach(Step::Promote)?;
        undo.mv(&layout.plugins_dir.join(id), &removing_dir)?;
        undo.mv(
            &receipt::path_of(&layout.receipts_dir, id),
            &removing_receipt,
        )?;
        if exists(&previous_dir) {
            undo.mv(&previous_dir, &dropped_dir)?;
        }
        if exists(&previous_receipt) {
            undo.mv(&previous_receipt, &dropped_receipt)?;
        }
        undo.reach(Step::Revision)?;
        revision::bump(&layout.revision_file).map_err(io::Error::other)?;
        undo.reach(Step::Commit)?;
        for leftover in [removing_dir, removing_receipt, dropped_dir, dropped_receipt] {
            remove_any(&leftover)?;
        }
        Ok(outcome.clone())
    })();
    undo.finish(id, result)
}
