//! The step `lay_defaults` (spec 08): every user gets the link from their
//! configuration to the shipped defaults, and the system files of the plan
//! are checked against the copies the record holds.

use std::path::Path;

use rachi_host::Host;
use rachi_paths::UserPaths;
use serde_json::{Value, json};

use crate::aside::{HomeUser, home_users, make_parents, missing_parents};
use crate::error::{ApplyError, Result};
use crate::step_run::StepRun;

/// The packages bring the system files of the plan, so this step lays no
/// content for them: it notes the ones that were not there before (undo
/// removes them) and checks the copies of the ones that were.
pub(crate) fn run(host: &mut dyn Host, run: &StepRun<'_>, files: &[String]) -> Result<Value> {
    check_copies(host, run)?;
    let mut linked = 0;
    let mut kept = 0;
    for user in home_users(host, run.paths)? {
        if lay_link(host, run, &user)? {
            linked += 1;
        } else {
            kept += 1;
        }
    }
    let mut laid = Vec::new();
    for path in files {
        let known = run
            .record
            .replaced_files(host)?
            .iter()
            .any(|file| &file.path == path);
        if !known && host.exists(Path::new(path))? {
            run.progress(
                host,
                json!({ "laid_file": { "path": path, "existed": false } }),
            )?;
            run.record.note_laid(host, path)?;
            laid.push(path.clone());
        }
    }
    Ok(json!({ "links": linked, "links_kept": kept, "laid_files": laid }))
}

/// Every file the record says existed must have its copy: the packages
/// have been installed over it by now, and the copy is all that is left.
fn check_copies(host: &mut dyn Host, run: &StepRun<'_>) -> Result<()> {
    for file in run.record.replaced_files(host)? {
        if file.existed && !host.exists(&run.record.copy_of(&file.path))? {
            return Err(ApplyError::Record(format!(
                "the copy of {} is missing from the record",
                file.path
            )));
        }
    }
    Ok(())
}

/// Makes `~/.config/rachi/defaults` point at the shipped defaults. A link
/// that is already right is left; anything else that is there is the
/// user's and stays (nothing of theirs is replaced). `true` when a link was
/// made.
fn lay_link(host: &mut dyn Host, run: &StepRun<'_>, user: &HomeUser) -> Result<bool> {
    let home = user.home.clone().into_os_string();
    let Some(user_paths) = UserPaths::from_lookup(|name| (name == "HOME").then(|| home.clone()))
    else {
        return Ok(false);
    };
    let link = user_paths.defaults_link();
    let target = user_paths.defaults_target(run.paths);
    if host.exists(&link)? || points_somewhere(host, &link)? {
        return Ok(false);
    }
    let (link_text, target_text) = (link.to_string_lossy(), target.to_string_lossy());
    let made = missing_parents(host, &link, Some(&user.home))?;
    let detail = json!({ "defaults_link": {
        "user": user.name, "link": link_text, "target": target_text,
        "uid": user.uid, "gid": user.gid, "made_directories": made,
    } });
    run.progress(host, detail)?;
    make_parents(host, user, &link)?;
    let make = [
        "ln",
        "--symbolic",
        "--no-dereference",
        &target_text,
        &link_text,
    ];
    host.run(&make, None)?.checked(&make)?;
    let owner = format!("{}:{}", user.uid, user.gid);
    let give = ["chown", "--no-dereference", owner.as_str(), &link_text];
    host.run(&give, None)?.checked(&give)?;
    Ok(true)
}

/// A link whose target is missing does not `exists`, but it is there.
fn points_somewhere(host: &mut dyn Host, link: &Path) -> Result<bool> {
    let argv = ["readlink", &link.to_string_lossy()];
    Ok(host.query(&argv)?.success())
}
