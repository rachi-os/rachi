//! The generations the shell loads plugins through (05.3).
//!
//! The shell caches a component by its path, so a changed plugin loaded from the same path is not
//! reread. Each set of installed plugins is therefore shown to it as `<loads>/g<N>/<id>`, symlinks to
//! the installed directories, and a new revision makes a new `g<N>`: the shell loads from it and then
//! releases the old one. Everything lives under the runtime directory (`UserPaths::plugin_loads_dir`),
//! so nothing survives a session; `start` also clears what a crashed session left.
//!
//! Lifecycle of a generation: made by [`Generations::advance`] (current), replaced as current by the
//! next `advance` (still in use), removed by [`Generations::release`]. The current one is never removed.
//!
//! A caller that lives for one command (the helper the shell runs on each revision change) uses
//! [`Generations::open`]: the state is kept in `state.json` inside the loads directory and read back.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::installed::Scan;

const STATE_FILE: &str = "state.json";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedState {
    next_number: u64,
    current: Option<(u64, u64)>,
    in_use: BTreeSet<u64>,
}

/// The generations of one session.
#[derive(Debug)]
pub struct Generations {
    loads_dir: PathBuf,
    next_number: u64,
    current: Option<(u64, u64)>,
    in_use: BTreeSet<u64>,
}

impl Generations {
    /// Begins a session: whatever `loads_dir` holds is from a previous one and is removed.
    pub fn start(loads_dir: &Path) -> io::Result<Self> {
        match fs::remove_dir_all(loads_dir) {
            Err(cause) if cause.kind() != io::ErrorKind::NotFound => return Err(cause),
            _ => {}
        }
        fs::create_dir_all(loads_dir)?;
        Ok(Self {
            loads_dir: loads_dir.to_owned(),
            next_number: 1,
            current: None,
            in_use: BTreeSet::new(),
        })
    }

    fn save(&self) -> io::Result<()> {
        let state = SavedState {
            next_number: self.next_number,
            current: self.current,
            in_use: self.in_use.clone(),
        };
        let text = serde_json::to_string(&state).map_err(io::Error::other)?;
        let staging = self.loads_dir.join(format!("{STATE_FILE}.tmp"));
        fs::write(&staging, text)?;
        fs::rename(staging, self.loads_dir.join(STATE_FILE))
    }

    /// Continues the session `loads_dir` holds, or begins one (see [`Generations::start`]) when it holds
    /// none or its state cannot be read.
    pub fn open(loads_dir: &Path) -> io::Result<Self> {
        let saved = fs::read_to_string(loads_dir.join(STATE_FILE))
            .ok()
            .and_then(|text| serde_json::from_str::<SavedState>(&text).ok());
        let Some(saved) = saved else {
            return Self::start(loads_dir);
        };
        Ok(Self {
            loads_dir: loads_dir.to_owned(),
            next_number: saved.next_number,
            current: saved.current,
            in_use: saved.in_use,
        })
    }

    /// The number of the current generation.
    pub fn current(&self) -> Option<u64> {
        self.current.map(|(number, _)| number)
    }

    /// Where the shell loads plugin `id` of generation `number` from.
    pub fn path_of(&self, number: u64, id: &str) -> PathBuf {
        self.generation_dir(number).join(id)
    }

    /// Makes a new generation of `scan.loaded` when `revision` is not the one the current generation
    /// was made for; the previous current one stays until released. Returns the new number, or
    /// `None` when nothing changed.
    pub fn advance(&mut self, revision: u64, scan: &Scan) -> io::Result<Option<u64>> {
        if self
            .current
            .is_some_and(|(_, made_for)| made_for == revision)
        {
            return Ok(None);
        }
        let number = self.next_number;
        let directory = self.generation_dir(number);
        if let Err(cause) = link_all(&directory, scan) {
            let _ = fs::remove_dir_all(&directory);
            return Err(cause);
        }
        self.next_number += 1;
        if let Some((previous, _)) = self.current {
            self.in_use.insert(previous);
        }
        self.current = Some((number, revision));
        self.save()?;
        Ok(Some(number))
    }

    /// The shell no longer uses generation `number`: its directory goes. Returns whether something
    /// was removed; the current generation and unknown numbers are left alone.
    pub fn release(&mut self, number: u64) -> io::Result<bool> {
        if !self.in_use.contains(&number) {
            return Ok(false);
        }
        fs::remove_dir_all(self.generation_dir(number))?;
        self.in_use.remove(&number);
        self.save()?;
        Ok(true)
    }

    fn generation_dir(&self, number: u64) -> PathBuf {
        self.loads_dir.join(format!("g{number}"))
    }
}

fn link_all(directory: &Path, scan: &Scan) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    for plugin in &scan.loaded {
        symlink(&plugin.directory, directory.join(&plugin.id))?;
    }
    Ok(())
}
