//! `rachi plugin install` as a file transaction (05.3), the library part.
//!
//! The steps: plan (every path is checked, nothing is written), journal, stage the files next to
//! the target, rename into place, write the receipt, raise the revision, drop the journal. A failure anywhere rolls
//! back by the journal and leaves nothing: no directory, no receipt. The install only puts files
//! down; it never enables a widget and never starts a service.

mod journal;
mod source;
mod whitelist;

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rachi_agent::{AgentError, ExitCode};

use crate::errors;
use crate::manifest::Manifest;
use crate::qml::validate_qml;
use crate::receipt::{self, Receipt, ReceiptState};
use crate::revision;
use crate::validate::{Finding, validate};

pub use journal::Journal;
pub use source::check_source;
pub use whitelist::{Content, Reason, classify};

const MANIFEST_FILE: &str = "manifest.json";
const MAX_ID_BYTES: usize = 64;

/// Where an install writes: the directory of plugins and the directory of receipts of one scope
/// (`UserPaths::plugins_dir`/`plugin_receipts_dir`, `SystemPaths::...`). Both are on one
/// filesystem with the staging directory the install makes in `plugins_dir`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub plugins_dir: PathBuf,
    pub receipts_dir: PathBuf,
    /// `revision.json` of the scope (`plugin_revision_file`), raised by every install.
    pub revision_file: PathBuf,
}

impl Layout {
    pub fn journal_path(&self, id: &str) -> PathBuf {
        self.receipts_dir
            .join(format!(".{id}.install-journal.json"))
    }

    /// The journal of an update, rollback or uninstall (`change::ChangeJournal`).
    pub fn change_journal_path(&self, id: &str) -> PathBuf {
        self.receipts_dir.join(format!(".{id}.change-journal.json"))
    }

    pub(crate) fn change_journal_temp(&self, id: &str) -> PathBuf {
        self.receipts_dir.join(format!(".{id}.change-journal.tmp"))
    }

    /// Where the version replaced by the last update waits for a rollback (05.3 is silent on the
    /// place): next to the plugin, hidden by its leading dot.
    pub fn previous_dir(&self, id: &str) -> PathBuf {
        self.plugins_dir.join(format!(".{id}.previous"))
    }

    /// The receipt that goes with [`Layout::previous_dir`].
    pub fn previous_receipt(&self, id: &str) -> PathBuf {
        self.receipts_dir.join(format!(".{id}.previous.json"))
    }

    pub(crate) fn staging_path(&self, id: &str) -> PathBuf {
        self.plugins_dir.join(format!(".{id}.staging"))
    }
}

/// A point of the install where a fault can be injected; the hook runs just before the step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Journal,
    /// The file with this index of the plan.
    Stage(usize),
    Promote,
    Receipt,
    /// The revision counter is raised.
    Revision,
    Commit,
}

/// What an install put in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    pub version: String,
    pub directory: PathBuf,
    pub receipt: Receipt,
}

#[derive(Debug)]
pub enum InstallError {
    OutsideWhitelist {
        path: String,
        reason: Reason,
    },
    SourceInvalid(String),
    /// The source is not inside the directory of the packages of our repository (ADR-0038).
    SourceForeign {
        source: String,
        allowed: String,
    },
    /// The manifest has findings of `validate` (T6).
    ManifestInvalid(Vec<Finding>),
    /// The QML or JavaScript has findings of `validate_qml` (ADR-0066 p. 5).
    QmlInvalid(Vec<Finding>),
    AlreadyInstalled(String),
    /// The id has no valid receipt and directory: nothing to update, roll back or remove.
    NotInstalled(String),
    NoPrevious(String),
    /// A journal of an interrupted change is there; `change::recover` settles it first.
    RecoveryPending(String),
    /// The source is older than the installed version and the downgrade was not allowed.
    DowngradeRefused {
        id: String,
        installed: String,
        offered: String,
    },
    /// Files in the plugin directory the receipt does not list.
    UnlistedFiles {
        id: String,
        files: Vec<String>,
    },
    /// A step failed; the rollback finished.
    Failed {
        id: String,
        step: Step,
        cause: io::Error,
    },
    /// A step failed and so did the rollback; the journal stays for `recover`.
    RollbackFailed {
        id: String,
        step: Step,
        cause: io::Error,
        rollback: io::Error,
    },
}

impl InstallError {
    /// The stable error id.
    pub fn id(&self) -> &'static str {
        self.spec().id
    }

    /// The exit code of the command that meets this error.
    pub fn code(&self) -> ExitCode {
        self.spec().code
    }

    fn spec(&self) -> rachi_agent::ErrorSpec {
        match self {
            Self::OutsideWhitelist { .. } => errors::PATH_OUTSIDE_WHITELIST,
            Self::SourceInvalid(_) => errors::SOURCE_INVALID,
            Self::SourceForeign { .. } => errors::SOURCE_FOREIGN,
            Self::AlreadyInstalled(_) => errors::ALREADY_INSTALLED,
            Self::ManifestInvalid(_) => errors::MANIFEST_INVALID,
            Self::QmlInvalid(_) => errors::QML_INVALID,
            Self::NotInstalled(_) => errors::NOT_INSTALLED,
            Self::NoPrevious(_) => errors::NO_PREVIOUS,
            Self::RecoveryPending(_) => errors::RECOVERY_PENDING,
            Self::DowngradeRefused { .. } => errors::DOWNGRADE_REFUSED,
            Self::UnlistedFiles { .. } => errors::UNLISTED_FILES,
            Self::Failed { .. } => errors::INSTALL_FAILED,
            Self::RollbackFailed { .. } => errors::ROLLBACK_FAILED,
        }
    }

    pub fn into_agent_error(self) -> AgentError {
        let error = AgentError::new(self.spec(), self.to_string());
        match self {
            Self::OutsideWhitelist { path, reason } => {
                error.detail("path", path).detail("reason", reason.as_str())
            }
            Self::SourceInvalid(reason) => error.detail("reason", reason),
            Self::SourceForeign { source, allowed } => {
                error.detail("source", source).detail("allowed", allowed)
            }
            Self::ManifestInvalid(findings) | Self::QmlInvalid(findings) => error.detail(
                "findings",
                serde_json::to_value(findings).unwrap_or_default(),
            ),
            Self::AlreadyInstalled(id)
            | Self::NotInstalled(id)
            | Self::NoPrevious(id)
            | Self::RecoveryPending(id) => error.detail("plugin", id),
            Self::DowngradeRefused {
                id,
                installed,
                offered,
            } => error
                .detail("plugin", id)
                .detail("installed", installed)
                .detail("offered", offered),
            Self::UnlistedFiles { id, files } => error.detail("plugin", id).detail("files", files),
            Self::Failed { id, step, .. } => error
                .detail("plugin", id)
                .detail("step", format!("{step:?}")),
            Self::RollbackFailed { id, rollback, .. } => error
                .detail("plugin", id)
                .detail("reason", rollback.to_string()),
        }
    }
}

impl fmt::Display for InstallError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutsideWhitelist { path, reason } => {
                write!(formatter, "`{path}` is not placed by the install: {reason}")
            }
            Self::SourceInvalid(reason) => write!(formatter, "not an installable plugin: {reason}"),
            Self::SourceForeign { source, allowed } => write!(
                formatter,
                "`{source}` is not a package of our repository: only plugins under `{allowed}` are installed (third-party plugins come after v1.0, ADR-0038)"
            ),
            Self::AlreadyInstalled(id) => write!(formatter, "plugin `{id}` is already installed"),
            Self::ManifestInvalid(findings) => {
                let ids: Vec<&str> = findings.iter().map(|finding| finding.id.as_str()).collect();
                write!(formatter, "the manifest has findings: {}", ids.join(", "))
            }
            Self::QmlInvalid(findings) => write!(
                formatter,
                "the QML of the plugin has {} findings; `rachi plugin validate <dir>` lists them",
                findings.len()
            ),
            Self::NotInstalled(id) => write!(formatter, "plugin `{id}` is not installed"),
            Self::NoPrevious(id) => write!(formatter, "no earlier version of `{id}` is kept"),
            Self::RecoveryPending(id) => write!(
                formatter,
                "an earlier change of `{id}` was interrupted; recover it first"
            ),
            Self::DowngradeRefused {
                id,
                installed,
                offered,
            } => write!(
                formatter,
                "`{id}` {offered} is older than the installed {installed}; pass --allow-downgrade to take it"
            ),
            Self::UnlistedFiles { id, files } => write!(
                formatter,
                "`{id}` has files its receipt does not list: {}",
                files.join(", ")
            ),
            Self::Failed { id, step, cause } => {
                write!(
                    formatter,
                    "install of `{id}` failed at {step:?} and was rolled back: {cause}"
                )
            }
            Self::RollbackFailed {
                id,
                step,
                cause,
                rollback,
            } => write!(
                formatter,
                "install of `{id}` failed at {step:?} ({cause}) and the rollback failed: {rollback}"
            ),
        }
    }
}

impl std::error::Error for InstallError {}

pub(crate) struct Plan {
    pub(crate) manifest: Manifest,
    pub(crate) files: Vec<String>,
}

/// Installs the plugin in `source` and puts nothing else anywhere.
pub fn install(source: &Path, layout: &Layout) -> Result<Installed, InstallError> {
    install_with(source, layout, &mut |_| Ok(()))
}

/// [`install`] with a hook called before every step; an `Err` from it fails that step. Tests use
/// it to inject a fault at each point.
pub fn install_with(
    source: &Path,
    layout: &Layout,
    checkpoint: &mut dyn FnMut(Step) -> io::Result<()>,
) -> Result<Installed, InstallError> {
    let plan = preflight(source, layout)?;
    let id = plan.manifest.id.clone();
    let plugin_dir = layout.plugins_dir.join(&id);
    let journal = Journal {
        id: id.clone(),
        staging: layout.staging_path(&id),
        plugin_dir,
    };
    let mut current = Step::Journal;
    let fresh = missing_directories(&[&layout.plugins_dir, &layout.receipts_dir]);
    match run(source, layout, &plan, &journal, checkpoint, &mut current) {
        Ok(installed) => Ok(installed),
        Err(cause) => match rollback(layout, &journal) {
            Ok(()) => match QmlRefused::of(&cause) {
                Some(findings) => {
                    // Only what this call made and what is empty again goes.
                    for directory in fresh {
                        let _ = fs::remove_dir(directory);
                    }
                    Err(InstallError::QmlInvalid(findings))
                }
                None => Err(InstallError::Failed {
                    id,
                    step: current,
                    cause,
                }),
            },
            Err(rollback) => Err(InstallError::RollbackFailed {
                id,
                step: current,
                cause,
                rollback,
            }),
        },
    }
}

/// Every check of an install, writing nothing: the source, the whitelist, and that no plugin of
/// this id is there. `rachi plugin install --dry-run` stops here.
pub(crate) fn preflight(source: &Path, layout: &Layout) -> Result<Plan, InstallError> {
    let plan = plan(source)?;
    let id = &plan.manifest.id;
    if layout.plugins_dir.join(id).exists()
        || !matches!(
            receipt::read(&layout.receipts_dir, id),
            ReceiptState::Missing
        )
        || layout.journal_path(id).exists()
        || layout.change_journal_path(id).exists()
    {
        return Err(InstallError::AlreadyInstalled(id.clone()));
    }
    Ok(plan)
}

/// Copies the planned files of `source` into `target`; `before` runs before each, by index.
pub(crate) fn copy_planned(
    source: &Path,
    plan: &Plan,
    target: &Path,
    before: &mut dyn FnMut(usize) -> io::Result<()>,
) -> io::Result<()> {
    for (index, relative) in plan.files.iter().enumerate() {
        before(index)?;
        let destination = target.join(relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source.join(relative), destination)?;
    }
    Ok(())
}

/// How an interrupted change is settled (`recover`), or what `recover` would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    /// No journal: nothing to settle.
    Nothing,
    /// The change is taken back.
    Undone,
    /// The change is completed.
    Finished,
}

/// What `recover` does with the install journal of `id`: with a receipt in place the install was
/// complete and only the journal goes; without one everything the journal names is removed.
pub fn install_recovery_of(layout: &Layout, id: &str) -> io::Result<Recovery> {
    let Some(journal) = Journal::read(layout, id)? else {
        return Ok(Recovery::Nothing);
    };
    let complete = matches!(
        receipt::read(&layout.receipts_dir, id),
        ReceiptState::Valid(_)
    ) && journal.plugin_dir.is_dir();
    Ok(if complete {
        Recovery::Finished
    } else {
        Recovery::Undone
    })
}

/// Finishes what a crashed install left, by [`install_recovery_of`].
pub fn recover(layout: &Layout, id: &str) -> io::Result<()> {
    let Some(journal) = Journal::read(layout, id)? else {
        return Ok(());
    };
    match install_recovery_of(layout, id)? {
        Recovery::Finished => Journal::remove(layout, id),
        _ => rollback(layout, &journal),
    }
}

fn run(
    source: &Path,
    layout: &Layout,
    plan: &Plan,
    journal: &Journal,
    checkpoint: &mut dyn FnMut(Step) -> io::Result<()>,
    current: &mut Step,
) -> io::Result<Installed> {
    let mut reach = |step: Step| {
        *current = step;
        checkpoint(step)
    };
    reach(Step::Journal)?;
    journal.write(layout)?;
    fs::create_dir_all(&layout.plugins_dir)?;
    fs::create_dir(&journal.staging)?;
    copy_planned(source, plan, &journal.staging, &mut |index| {
        reach(Step::Stage(index))
    })?;
    check_staged(&journal.staging)?;
    reach(Step::Promote)?;
    let receipt = Receipt::of_directory(
        &plan.manifest.id,
        &plan.manifest.version,
        &journal.staging,
        plan.manifest.kinds.clone(),
    )?;
    fs::rename(&journal.staging, &journal.plugin_dir)?;
    reach(Step::Receipt)?;
    receipt::write(&layout.receipts_dir, &receipt)?;
    reach(Step::Revision)?;
    revision::bump(&layout.revision_file).map_err(io::Error::other)?;
    reach(Step::Commit)?;
    Journal::remove(layout, &journal.id)?;
    Ok(Installed {
        id: plan.manifest.id.clone(),
        version: plan.manifest.version.clone(),
        directory: journal.plugin_dir.clone(),
        receipt,
    })
}

/// Removes everything the journal names, then the journal.
fn rollback(layout: &Layout, journal: &Journal) -> io::Result<()> {
    let id = &journal.id;
    journal::ignore_missing(fs::remove_dir_all(&journal.staging))?;
    journal::ignore_missing(fs::remove_dir_all(&journal.plugin_dir))?;
    journal::ignore_missing(fs::remove_file(receipt::path_of(&layout.receipts_dir, id)))?;
    journal::ignore_missing(fs::remove_file(receipt::temp_path_of(
        &layout.receipts_dir,
        id,
    )))?;
    Journal::remove(layout, id)
}

/// Reads the source and checks every path against the whitelist; writes nothing.
pub(crate) fn plan(source: &Path) -> Result<Plan, InstallError> {
    let text = fs::read_to_string(source.join(MANIFEST_FILE))
        .map_err(|cause| InstallError::SourceInvalid(format!("{MANIFEST_FILE}: {cause}")))?;
    let manifest = Manifest::parse(&text)
        .map_err(|cause| InstallError::SourceInvalid(cause.message().to_owned()))?;
    check_id(&manifest.id)?;
    let findings = validate(&manifest);
    if !findings.is_empty() {
        return Err(InstallError::ManifestInvalid(findings));
    }
    let mut files = Vec::new();
    collect(source, "", &mut files)?;
    files.sort();
    for declared in declared_paths(&manifest) {
        classify(declared).map_err(|reason| InstallError::OutsideWhitelist {
            path: declared.to_owned(),
            reason,
        })?;
        if !files.iter().any(|file| file == declared) {
            return Err(InstallError::SourceInvalid(format!(
                "the manifest names `{declared}`, which is not in the source"
            )));
        }
    }
    // The early refusal, and the one `--dry-run` gives. The copy that would be installed is
    // checked again once it is staged (`check_staged`).
    let findings = validate_qml(source);
    if !findings.is_empty() {
        return Err(InstallError::QmlInvalid(findings));
    }
    Ok(Plan { manifest, files })
}

/// The findings of the staged copy, carried through the `io::Result` of a transaction.
#[derive(Debug)]
pub(crate) struct QmlRefused(pub(crate) Vec<Finding>);

impl fmt::Display for QmlRefused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "the staged QML has {} findings", self.0.len())
    }
}

impl std::error::Error for QmlRefused {}

impl QmlRefused {
    /// The findings, when `cause` is this refusal.
    pub(crate) fn of(cause: &io::Error) -> Option<Vec<Finding>> {
        let refused = cause.get_ref()?.downcast_ref::<Self>()?;
        Some(refused.0.clone())
    }
}

/// The QML check of ADR-0066 p. 5 on the bytes that will be installed: the staged copy, not the
/// source, which may have changed since it was looked at. The same check as `rachi plugin validate`.
pub(crate) fn check_staged(staging: &Path) -> io::Result<()> {
    let findings = validate_qml(staging);
    if findings.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(QmlRefused(findings)))
    }
}

/// The directories of `wanted` that do not exist yet, deepest first: what a refused install
/// removes again, so that it leaves nothing behind.
fn missing_directories(wanted: &[&Path]) -> Vec<PathBuf> {
    let mut missing: Vec<PathBuf> = wanted
        .iter()
        .flat_map(|path| path.ancestors())
        .filter(|path| !path.as_os_str().is_empty() && !path.exists())
        .map(Path::to_path_buf)
        .collect();
    missing.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    missing.dedup();
    missing
}

fn declared_paths(manifest: &Manifest) -> Vec<&str> {
    let points = &manifest.entry_points;
    [
        points.bar_widget.as_deref(),
        points.desktop_widget.as_deref(),
        points.launcher_provider.as_deref(),
        points.settings_page.as_deref(),
        manifest.settings_schema.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub(crate) fn check_id(id: &str) -> Result<(), InstallError> {
    let allowed = |character: char| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || matches!(character, '.' | '-' | '_')
    };
    if id.is_empty() || id.len() > MAX_ID_BYTES || id.starts_with('.') || !id.chars().all(allowed) {
        return Err(InstallError::SourceInvalid(format!(
            "`{id}` is not a plugin id: lower-case letters, digits, `.`, `-`, `_`, not starting with `.`"
        )));
    }
    Ok(())
}

fn collect(directory: &Path, prefix: &str, files: &mut Vec<String>) -> Result<(), InstallError> {
    let entries = fs::read_dir(directory).map_err(|cause| {
        InstallError::SourceInvalid(format!("{}: {cause}", directory.display()))
    })?;
    for entry in entries {
        let entry = entry.map_err(|cause| InstallError::SourceInvalid(cause.to_string()))?;
        let relative = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let kind = entry
            .file_type()
            .map_err(|cause| InstallError::SourceInvalid(format!("{relative}: {cause}")))?;
        let refuse = |reason| InstallError::OutsideWhitelist {
            path: relative.clone(),
            reason,
        };
        if kind.is_symlink() {
            return Err(refuse(Reason::Symlink));
        } else if kind.is_dir() {
            collect(&entry.path(), &format!("{relative}/"), files)?;
        } else if kind.is_file() {
            classify(&relative).map_err(refuse)?;
            files.push(relative);
        } else {
            return Err(refuse(Reason::NotRegular));
        }
    }
    Ok(())
}
