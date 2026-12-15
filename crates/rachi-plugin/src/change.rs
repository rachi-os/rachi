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

use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::install::{
    self, InstallError, Layout, QmlRefused, Step, check_staged, copy_planned, plan, preflight,
};
use crate::receipt::{self, Receipt, ReceiptState};
use crate::revision;

mod journal;

pub use install::Recovery;
pub use journal::ChangeJournal;
use journal::{Kind, Op, exists, remove_any};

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

/// A test seam: a checkpoint that returns [`Crash::error`] stops the change on the spot, as if
/// the process died there. Nothing is undone and the journal stays for [`recover`].
#[derive(Debug)]
pub struct Crash;

impl Crash {
    pub fn error() -> io::Error {
        io::Error::other(Self)
    }

    fn is(cause: &io::Error) -> bool {
        cause
            .get_ref()
            .is_some_and(|inner| inner.downcast_ref::<Self>().is_some())
    }
}

impl std::fmt::Display for Crash {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("simulated crash")
    }
}

impl std::error::Error for Crash {}

/// What `recover` would do for `id`, writing nothing: a change journal is settled forward once
/// its revision was raised and back before; an install journal as [`install::recover`] does.
pub fn recovery_of(layout: &Layout, id: &str) -> io::Result<Recovery> {
    match ChangeJournal::read(layout, id)? {
        Some(journal) if journal.raised => Ok(Recovery::Finished),
        Some(_) => Ok(Recovery::Undone),
        None => install::install_recovery_of(layout, id),
    }
}

/// Settles an interrupted install, update, rollback or uninstall by its journal; the direction
/// rules are in the module of [`ChangeJournal`]. Safe to run again.
pub fn recover(layout: &Layout, id: &str) -> io::Result<Recovery> {
    let Some(journal) = ChangeJournal::read(layout, id)? else {
        let recovery = install::install_recovery_of(layout, id)?;
        install::recover(layout, id)?;
        return Ok(recovery);
    };
    let recovery = recovery_of(layout, id)?;
    if recovery == Recovery::Finished {
        journal.finish()?;
    } else {
        journal.undo()?;
    }
    ChangeJournal::remove(layout, id)?;
    Ok(recovery)
}

/// Whether an update to an older version is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Downgrade {
    Refuse,
    Allow,
}

/// The order of two plugin versions by their dotted numbers (`1.10.0` after `1.9.0`; missing
/// parts are 0; a `-pre` or `+build` tail is ignored); none when either is not made of numbers.
pub fn version_order(left: &str, right: &str) -> Option<Ordering> {
    fn numbers(version: &str) -> Option<Vec<u64>> {
        let core = version.split(['-', '+']).next()?;
        let mut parts: Vec<u64> = core
            .split('.')
            .map(|part| part.parse().ok())
            .collect::<Option<_>>()?;
        while parts.last() == Some(&0) {
            parts.pop();
        }
        Some(parts)
    }
    Some(numbers(left)?.cmp(&numbers(right)?))
}

/// The steps taken so far, each written ahead to the journal.
struct Undo<'step> {
    layout: &'step Layout,
    journal: ChangeJournal,
    checkpoint: &'step mut dyn FnMut(Step) -> io::Result<()>,
    current: Step,
}

impl<'step> Undo<'step> {
    fn new(
        layout: &'step Layout,
        journal: ChangeJournal,
        checkpoint: &'step mut dyn FnMut(Step) -> io::Result<()>,
    ) -> Self {
        Self {
            layout,
            journal,
            checkpoint,
            current: Step::Journal,
        }
    }

    fn reach(&mut self, step: Step) -> io::Result<()> {
        self.current = step;
        (self.checkpoint)(step)
    }

    /// The first step: the journal exists before anything else is touched.
    fn open(&mut self) -> io::Result<()> {
        self.reach(Step::Journal)?;
        self.journal.write(self.layout)
    }

    fn mv(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        self.journal.ops.push(Op::Move {
            from: from.to_owned(),
            to: to.to_owned(),
        });
        self.journal.write(self.layout)?;
        fs::rename(from, to)
    }

    fn created(&mut self, path: &Path) -> io::Result<()> {
        self.journal.ops.push(Op::Create {
            path: path.to_owned(),
        });
        self.journal.write(self.layout)
    }

    /// Raises the revision and notes it: from here a crash is settled forward.
    fn raise(&mut self) -> io::Result<()> {
        self.reach(Step::Revision)?;
        revision::bump(&self.layout.revision_file).map_err(io::Error::other)?;
        self.journal.raised = true;
        self.journal.write(self.layout)
    }

    /// Drops what was moved aside, then the journal.
    fn commit(&mut self) -> io::Result<()> {
        self.reach(Step::Commit)?;
        self.journal.finish()?;
        ChangeJournal::remove(self.layout, &self.journal.id)
    }

    fn undo(&mut self) -> io::Result<()> {
        self.journal.undo()?;
        ChangeJournal::remove(self.layout, &self.journal.id)
    }

    fn finish(mut self, id: &str, outcome: io::Result<Changed>) -> Result<Changed, InstallError> {
        let step = self.current;
        match outcome {
            Ok(changed) => Ok(changed),
            Err(cause) if Crash::is(&cause) => Err(InstallError::Failed {
                id: id.to_owned(),
                step,
                cause,
            }),
            Err(cause) => match self.undo() {
                Ok(()) if QmlRefused::of(&cause).is_some() => Err(InstallError::QmlInvalid(
                    QmlRefused::of(&cause).unwrap_or_default(),
                )),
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

/// The receipt and the directory of an installed plugin, or `NotInstalled`; a journal of an
/// interrupted change is `RecoveryPending`.
fn installed(layout: &Layout, id: &str) -> Result<Receipt, InstallError> {
    if layout.change_journal_path(id).exists() || layout.journal_path(id).exists() {
        return Err(InstallError::RecoveryPending(id.to_owned()));
    }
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

fn refuse_older(
    id: &str,
    installed: &str,
    offered: &str,
    policy: Downgrade,
) -> Result<(), InstallError> {
    if policy == Downgrade::Refuse && version_order(offered, installed) == Some(Ordering::Less) {
        return Err(InstallError::DowngradeRefused {
            id: id.to_owned(),
            installed: installed.to_owned(),
            offered: offered.to_owned(),
        });
    }
    Ok(())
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
    check_update_with_policy(source, layout, Downgrade::Refuse)
}

pub fn check_update_with_policy(
    source: &Path,
    layout: &Layout,
    policy: Downgrade,
) -> Result<Changed, InstallError> {
    let plan = plan(source)?;
    let id = plan.manifest.id;
    let current = installed(layout, &id)?;
    let changed = current.version != plan.manifest.version;
    if changed {
        refuse_older(&id, &current.version, &plan.manifest.version, policy)?;
    }
    Ok(Changed {
        id,
        version: Some(plan.manifest.version),
        replaced: changed.then_some(current.version),
        changed,
    })
}

/// Replaces the installed plugin by the one in `source`, keeping the old files for a rollback.
/// An older version than the installed one is refused (`Downgrade::Refuse`).
pub fn update(source: &Path, layout: &Layout) -> Result<Changed, InstallError> {
    update_with(source, layout, &mut |_| Ok(()))
}

/// [`update`] with a hook called before every step, as [`crate::install::install_with`].
pub fn update_with(
    source: &Path,
    layout: &Layout,
    checkpoint: &mut dyn FnMut(Step) -> io::Result<()>,
) -> Result<Changed, InstallError> {
    update_with_policy(source, layout, Downgrade::Refuse, checkpoint)
}

pub fn update_with_policy(
    source: &Path,
    layout: &Layout,
    policy: Downgrade,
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
    refuse_older(&id, &current.version, &plan.manifest.version, policy)?;
    let (dropped_dir, dropped_receipt) = side(layout, &id, "dropped");
    let journal = ChangeJournal::new(
        &id,
        Kind::Update,
        vec![dropped_dir.clone(), dropped_receipt.clone()],
    );
    let mut undo = Undo::new(layout, journal, checkpoint);
    let outcome = (|| {
        undo.open()?;
        let staging = layout.staging_path(&id);
        remove_any(&staging)?;
        undo.created(&staging)?;
        fs::create_dir_all(&layout.plugins_dir)?;
        fs::create_dir(&staging)?;
        copy_planned(source, &plan, &staging, &mut |index| {
            undo.reach(Step::Stage(index))
        })?;
        check_staged(&staging)?;
        let fresh = Receipt::of_directory(
            &id,
            &plan.manifest.version,
            &staging,
            plan.manifest.kinds.clone(),
        )?;
        undo.reach(Step::Promote)?;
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
        undo.created(&receipt_file)?;
        receipt::write(&layout.receipts_dir, &fresh)?;
        undo.raise()?;
        undo.commit()?;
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
    let mut undo = Undo::new(
        layout,
        ChangeJournal::new(id, Kind::Rollback, Vec::new()),
        checkpoint,
    );
    let result = (|| {
        undo.open()?;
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
        undo.raise()?;
        undo.commit()?;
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
    let (removing_dir, removing_receipt) = side(layout, id, "removing");
    let (dropped_dir, dropped_receipt) = side(layout, id, "dropped");
    let journal = ChangeJournal::new(
        id,
        Kind::Uninstall,
        vec![
            removing_dir.clone(),
            removing_receipt.clone(),
            dropped_dir.clone(),
            dropped_receipt.clone(),
        ],
    );
    let mut undo = Undo::new(layout, journal, checkpoint);
    let result = (|| {
        undo.open()?;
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
        undo.raise()?;
        undo.commit()?;
        Ok(outcome.clone())
    })();
    undo.finish(id, result)
}
