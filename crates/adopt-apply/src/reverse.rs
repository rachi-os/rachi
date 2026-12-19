//! The reversal of each kind of change. Every one tolerates that the change
//! never happened: a `progress` line is written before its change, so a run
//! that was cut off leaves lines for changes that were not made.

use std::path::Path;

use rachi_host::Host;
use rachi_paths::SystemPaths;

use crate::aside::{carry, home_users, make_parents};
use crate::change::{Change, LinkMade};
use crate::error::{ApplyError, Result};
use crate::files::ReplacedFile;
use crate::hooks::hook_arguments;
use crate::journal::StepState;
use crate::names::INSTALL_PACKAGES;
use crate::packages::PackagesBefore;
use crate::record::Record;
use crate::step_modules::enabled_modules;
use crate::step_user_units;
use crate::takeover;
use crate::verify::file_differences;

/// What reversing one change came to.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The change was there and is taken back.
    Reversed(String),
    /// Not taken back on purpose; the person is told.
    Left(String),
    /// The change was never made, or is already taken back.
    Nothing,
}

/// What a reversal may need to know about the machine.
pub(crate) struct Machine<'machine> {
    pub record: &'machine Record,
    pub paths: &'machine SystemPaths,
}

impl Machine<'_> {
    pub fn reverse(&self, host: &mut dyn Host, change: &Change) -> Result<Outcome> {
        match change {
            Change::MovedAside(moved) => self.move_back(host, moved),
            Change::AddedPackages(names) => remove_packages(host, self.record, self.paths, names),
            Change::LaidFile { path } => remove_file(host, path, "file laid by the run"),
            Change::DefaultsLink(link) => remove_link(host, link),
            Change::EnabledService(unit) => disable(host, unit),
            Change::EnabledModule(module) => disable_module(host, module),
            Change::EnabledUserUnit(unit) => disable_user_unit(host, unit),
            Change::BootEntry => takeover::reverse::delete_entries(host, self.record),
            Change::BootOrder => takeover::reverse::restore_order(host, self.record),
            Change::WrittenFile { path, existed, .. } if *existed => {
                self.restore_recorded(host, path)
            }
            Change::WrittenFile {
                path,
                made_directories,
                ..
            } => {
                let outcome = remove_file(host, path, "file written by the run")?;
                remove_empty_directories(host, made_directories)?;
                Ok(outcome)
            }
        }
    }

    /// Puts a user's config back where it was, when that place is free. A
    /// config the user made there since stays, and so does the one set aside:
    /// both are theirs.
    fn move_back(&self, host: &mut dyn Host, moved: &crate::aside::MovedAside) -> Result<Outcome> {
        let (from, to) = (Path::new(&moved.from), Path::new(&moved.to));
        if !host.exists(to)? {
            return Ok(Outcome::Nothing);
        }
        if host.exists(from)? {
            return Ok(Outcome::Left(format!(
                "{} is taken again; the config set aside stays in {}",
                moved.from, moved.to
            )));
        }
        if let Some(parent) = from.parent()
            && !host.exists(parent)?
        {
            let users = home_users(host, self.paths)?;
            match users.iter().find(|user| user.name == moved.user) {
                Some(user) => make_parents(host, user, from)?,
                None => {
                    return Ok(Outcome::Left(format!(
                        "{} cannot be put back: user {} has no home any more; it stays in {}",
                        moved.from, moved.user, moved.to
                    )));
                }
            }
        }
        carry(host, to, from)?;
        Ok(Outcome::Reversed(format!("moved {} back", moved.from)))
    }

    /// The file as the record has it.
    pub fn restore_recorded(&self, host: &mut dyn Host, path: &str) -> Result<Outcome> {
        let index = self.record.replaced_files(host)?;
        match index.iter().find(|file| file.path == path) {
            Some(file) => self.restore(host, file),
            None => Ok(Outcome::Nothing),
        }
    }

    /// Puts back a file the record has a copy of, with its mode and owner;
    /// a file that already equals its copy is not touched. A file that did
    /// not exist is removed.
    pub fn restore(&self, host: &mut dyn Host, file: &ReplacedFile) -> Result<Outcome> {
        let Some(ownership) = file.ownership.filter(|_| file.existed) else {
            return remove_file(host, &file.path, "file the run brought");
        };
        if file_differences(host, self.record, file)?.is_empty() {
            return Ok(Outcome::Nothing);
        }
        let target = Path::new(&file.path);
        if let Some(parent) = target.parent()
            && !host.exists(parent)?
        {
            host.create_dir(parent)?;
        }
        let copy = self.record.read(host, &self.record.copy_of(&file.path))?;
        host.write_atomic(target, &copy, ownership.mode)?;
        let owner = format!("{}:{}", ownership.uid, ownership.gid);
        let argv = ["chown", owner.as_str(), file.path.as_str()];
        host.run(&argv, None)?.checked(&argv)?;
        Ok(Outcome::Reversed(format!("restored {}", file.path)))
    }
}

fn remove_file(host: &mut dyn Host, path: &str, what: &str) -> Result<Outcome> {
    if !host.exists(Path::new(path))? {
        return Ok(Outcome::Nothing);
    }
    host.remove(Path::new(path))?;
    Ok(Outcome::Reversed(format!("removed {what} {path}")))
}

/// Removes the link only while it still points where the run pointed it: a
/// link the user changed since is theirs. The directories made for it go
/// too while empty, also when the link was never made or is already gone.
fn remove_link(host: &mut dyn Host, link: &LinkMade) -> Result<Outcome> {
    let argv = ["readlink", link.link.as_str()];
    let answer = host.query(&argv)?;
    if !answer.success() {
        remove_empty_directories(host, &link.made_directories)?;
        return Ok(Outcome::Nothing);
    }
    if answer.stdout_text().trim() != link.target {
        return Ok(Outcome::Left(format!(
            "{} points elsewhere now; it stays",
            link.link
        )));
    }
    host.remove(Path::new(&link.link))?;
    remove_empty_directories(host, &link.made_directories)?;
    Ok(Outcome::Reversed(format!("removed the link {}", link.link)))
}

/// The directories a run made, innermost first, each only while it is
/// empty: something put there since is not the run's, and keeps its place.
fn remove_empty_directories(host: &mut dyn Host, outermost_first: &[String]) -> Result<()> {
    for directory in outermost_first.iter().rev() {
        let empty = host
            .list(Path::new(directory))?
            .is_some_and(|names| names.is_empty());
        if !empty {
            return Ok(());
        }
        let argv = ["rmdir", directory.as_str()];
        host.run(&argv, None)?.checked(&argv)?;
    }
    Ok(())
}

fn disable(host: &mut dyn Host, unit: &str) -> Result<Outcome> {
    if !host.query(&["systemctl", "is-enabled", unit])?.success() {
        return Ok(Outcome::Nothing);
    }
    let argv = ["systemctl", "disable", unit];
    host.run(&argv, None)?.checked(&argv)?;
    Ok(Outcome::Reversed(format!("disabled {unit}")))
}

fn disable_module(host: &mut dyn Host, module: &str) -> Result<Outcome> {
    if !enabled_modules(host)?
        .iter()
        .any(|enabled| enabled == module)
    {
        return Ok(Outcome::Nothing);
    }
    let argv = ["rachi", "module", "disable", module];
    host.run(&argv, None)?.checked(&argv)?;
    Ok(Outcome::Reversed(format!("disabled the module {module}")))
}

fn disable_user_unit(host: &mut dyn Host, unit: &str) -> Result<Outcome> {
    if !step_user_units::is_enabled(host, unit)? {
        return Ok(Outcome::Nothing);
    }
    let argv = ["systemctl", "--global", "disable", unit];
    host.run(&argv, None)?.checked(&argv)?;
    Ok(Outcome::Reversed(format!("disabled {unit} for users")))
}

/// One call with the packages the run added that are still installed and
/// the dependencies they brought: installed as dependencies now, absent from
/// the list taken before the run. When the package step never finished (the
/// power was cut or pacman failed) everything absent from that list goes,
/// explicit or not: a pacman that was cut leaves dependencies marked as
/// explicit (seen in the VM scenario), and nobody could install anything between the cut and the undo,
/// because a new run refuses while this one is unfinished. Removing the added packages alone is
/// refused when a dependency they brought needs one of them back. When the
/// package manager refuses anyway (something else needs them now) the error
/// names the packages and the machine is left as it is.
fn remove_packages(
    host: &mut dyn Host,
    record: &Record,
    paths: &SystemPaths,
    names: &[String],
) -> Result<Outcome> {
    let now = PackagesBefore::read(host)?;
    let installed_now = package_names(&now.installed);
    let mut present: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| installed_now.contains(name))
        .collect();
    if host.exists(&record.packages_path())? {
        let before = record.packages_before(host)?;
        let before = package_names(&before.installed);
        let explicit_now = package_names(&now.explicit);
        let finished = install_finished(host, record)?;
        present.extend(
            installed_now
                .iter()
                .copied()
                .filter(|name| !before.contains(name))
                .filter(|name| !finished || !explicit_now.contains(name))
                .filter(|name| !names.iter().any(|added| added == name)),
        );
    }
    if present.is_empty() {
        return Ok(Outcome::Nothing);
    }
    let unlocked = remove_lock_of_a_cut_run(host, record, paths)?;
    present.sort_unstable();
    present.dedup();
    let hooks = hook_arguments(host, record, paths)?;
    let mut argv = vec!["pacman", "--remove", "--nosave", "--noconfirm"];
    argv.extend(hooks.iter().map(String::as_str));
    argv.extend(present.iter().copied());
    let output = host.run(&argv, None)?;
    if !output.success() {
        return Err(ApplyError::PackagesInUse {
            packages: present.iter().map(|name| (*name).to_owned()).collect(),
            cause: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    let removed = format!("removed the packages {}", present.join(", "));
    Ok(Outcome::Reversed(if unlocked {
        format!("removed the lock the cut run left; {removed}")
    } else {
        removed
    }))
}

/// A run whose package step never finished may have died holding the lock
/// of the package database (a power cut leaves the file behind), and every
/// removal refuses while it is there. It goes when no package manager runs:
/// then nobody holds it. `true` when it was removed.
fn remove_lock_of_a_cut_run(
    host: &mut dyn Host,
    record: &Record,
    paths: &SystemPaths,
) -> Result<bool> {
    let lock = paths.package_db_lock();
    if install_finished(host, record)? || !host.exists(&lock)? {
        return Ok(false);
    }
    if host.query(&["pgrep", "--exact", "pacman"])?.success() {
        return Ok(false);
    }
    host.remove(&lock)?;
    Ok(true)
}

fn package_names(lines: &[String]) -> Vec<&str> {
    lines
        .iter()
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

/// Whether the journal has the package step as `done`.
fn install_finished(host: &mut dyn Host, record: &Record) -> Result<bool> {
    Ok(record
        .journal(host)?
        .iter()
        .any(|entry| entry.step == INSTALL_PACKAGES && entry.state == StepState::Done))
}
