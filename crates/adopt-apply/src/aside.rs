//! Sets a user's own configuration aside. Nothing is deleted: the user's
//! files move to `~/.local/share/rachi/adopt-<stamp>/` and stay theirs.

use std::path::{Path, PathBuf};

use rachi_host::{Host, HostError};
use rachi_paths::{SystemPaths, adopt_aside_dir};
use rachi_snap::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::Result;
use crate::journal::StepState;
use crate::record::{JournalEntryAt, Record};
use crate::stat::ownership_of;

const FIRST_HUMAN_UID: u32 = 1000;
const LAST_HUMAN_UID: u32 = 60_000;
const STEP: &str = "move_user_configs";

/// A user of the machine who has a home directory there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeUser {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
    pub home: PathBuf,
}

/// One config that was moved, as the journal states it before the move.
/// Undo reads these lines to put each back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovedAside {
    pub user: String,
    pub from: String,
    pub to: String,
    pub uid: u32,
    pub gid: u32,
}

/// The people of the local user database: the user ids of human accounts,
/// whose home is an absolute path that exists.
pub fn home_users(host: &mut dyn Host, paths: &SystemPaths) -> Result<Vec<HomeUser>> {
    let database = host.read(&paths.user_database())?.unwrap_or_default();
    let mut users = Vec::new();
    for line in String::from_utf8_lossy(&database).lines() {
        let Some(user) = parse_user(line) else {
            continue;
        };
        if host.exists(&user.home)? {
            users.push(user);
        }
    }
    Ok(users)
}

fn parse_user(line: &str) -> Option<HomeUser> {
    let fields: Vec<&str> = line.split(':').collect();
    let name = (*fields.first()?).to_owned();
    let uid: u32 = fields.get(2)?.parse().ok()?;
    let gid: u32 = fields.get(3)?.parse().ok()?;
    let home = Path::new(fields.get(5)?);
    let human = (FIRST_HUMAN_UID..LAST_HUMAN_UID).contains(&uid);
    (human && home.is_absolute()).then(|| HomeUser {
        name,
        uid,
        gid,
        home: home.to_path_buf(),
    })
}

impl Record {
    /// Moves each of `configs` (paths below the home) that exists, for every
    /// user. A line `progress` with the move is journaled before it is made.
    pub fn move_user_configs(
        &self,
        host: &mut dyn Host,
        paths: &SystemPaths,
        index: usize,
        configs: &[String],
        clock: fn() -> Timestamp,
    ) -> Result<Vec<MovedAside>> {
        let mut moved = Vec::new();
        for user in home_users(host, paths)? {
            let aside = adopt_aside_dir(&user.home, &self.stamp());
            for relative in configs {
                let from = user.home.join(relative);
                if !host.exists(&from)? {
                    continue;
                }
                let to = aside.join(relative);
                let source = from.to_string_lossy().into_owned();
                let owner = ownership_of(host, &source)?;
                let entry = MovedAside {
                    user: user.name.clone(),
                    from: source,
                    to: to.to_string_lossy().into_owned(),
                    uid: owner.uid,
                    gid: owner.gid,
                };
                let at = JournalEntryAt {
                    index,
                    step: STEP,
                    state: StepState::Progress,
                    at: clock(),
                };
                self.log(host, at, Some(json!({ "moved_aside": entry })))?;
                make_parents(host, &user, &to)?;
                carry(host, &from, &to)?;
                moved.push(entry);
            }
        }
        Ok(moved)
    }
}

/// Makes the directories above `target` that are not there and gives them
/// to the user, so root does not leave its own directories in a home.
pub(crate) fn make_parents(host: &mut dyn Host, user: &HomeUser, target: &Path) -> Result<()> {
    for candidate in &missing_parents(host, target, Some(&user.home))? {
        host.create_dir(candidate)?;
        let owner = format!("{}:{}", user.uid, user.gid);
        let argv = ["chown", owner.as_str(), &candidate.to_string_lossy()];
        host.run(&argv, None)?.checked(&argv)?;
    }
    Ok(())
}

/// A rename; where the two sides are on different file systems, a copy that
/// keeps owner and mode and then the removal of the original. The target is
/// never replaced.
pub(crate) fn carry(host: &mut dyn Host, from: &Path, to: &Path) -> Result<()> {
    if host.exists(to)? {
        return Err(HostError::new(
            format!("move {}", from.display()),
            format!("{} is already there", to.display()),
        )
        .into());
    }
    if host.rename(from, to).is_ok() {
        return Ok(());
    }
    let (source, target) = (from.to_string_lossy(), to.to_string_lossy());
    let copy = ["cp", "--archive", "--no-target-directory", &source, &target];
    host.run(&copy, None)?.checked(&copy)?;
    let remove = ["rm", "--recursive", "--force", &source];
    host.run(&remove, None)?.checked(&remove)?;
    Ok(())
}

/// The directories above `target` that are not there yet, outermost first:
/// what writing `target` will make. The walk ends at the first directory
/// that exists, or at `stop`.
pub(crate) fn missing_parents(
    host: &mut dyn Host,
    target: &Path,
    stop: Option<&Path>,
) -> Result<Vec<PathBuf>> {
    let mut missing = Vec::new();
    let mut directory = target.parent();
    while let Some(candidate) = directory {
        if Some(candidate) == stop || host.exists(candidate)? {
            break;
        }
        missing.push(candidate.to_path_buf());
        directory = candidate.parent();
    }
    missing.reverse();
    Ok(missing)
}
