//! A model of an Arch machine that keeps state: the package database, the
//! enabled units, who owns which file, the links. The tests of undo need it
//! because undo is judged by what the machine looks like afterwards.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

use rachi_host::{FakeHost, Output};
use rachi_paths::SystemPaths;

use super::firmware::{Firmware, lay_boot_files};
use super::{ENABLED_SERVICE, replaced_absent, replaced_present};

const VERSION: &str = "1.0-1";
/// Comes in as a dependency of `swaybg` and needs it back, as
/// `xdg-desktop-portal` needs `pipewire`: removing `swaybg` alone is refused.
pub const SWAYBG_DEPENDENCY: &str = "swaybg-portal";
const PASSWD: &str = "root:x:0:0::/root:/bin/bash\n\
alice:x:1000:1000::/home/alice:/bin/bash\n\
bob:x:1001:1001::/home/bob:/bin/bash\n";

/// The owner of the hook before the run: not root's usual one, so that a
/// restore that forgets the owner is seen.
pub const HOOK_OWNER: (u32, u32) = (0, 5);
pub const HOOK_MODE: u32 = 0o640;

#[derive(Default)]
struct State {
    installed: BTreeMap<String, String>,
    explicit: BTreeSet<String>,
    enabled: BTreeSet<String>,
    modules: BTreeSet<String>,
    modules_on: BTreeSet<String>,
    global_units_on: BTreeSet<String>,
    owners: BTreeMap<String, (u32, u32)>,
    refused: BTreeSet<String>,
    cut: Vec<String>,
    removals: Vec<Vec<String>>,
    firmware: Option<Firmware>,
}

/// The machine and a handle on its state.
pub struct Arch {
    pub host: FakeHost,
    state: Rc<RefCell<State>>,
}

impl Arch {
    pub fn new() -> Self {
        let state = Rc::new(RefCell::new(State::default()));
        {
            let mut inner = state.borrow_mut();
            for (name, version) in [("glibc", "2.42-1"), ("base", "3-1"), ("niri", "25.8-1")] {
                inner.installed.insert(name.to_owned(), version.to_owned());
            }
            inner
                .explicit
                .extend(["base".to_owned(), "niri".to_owned()]);
            inner.enabled.insert(ENABLED_SERVICE.to_owned());
            inner.owners.insert(replaced_present(), HOOK_OWNER);
        }
        let host = FakeHost::new()
            .with_file(SystemPaths::default().user_database(), PASSWD)
            .with_file("/home/alice/.config/niri/config.kdl", "alice's niri\n")
            .with_file("/home/alice/.config/other/keep", "untouched\n")
            .with_dir("/home/bob");
        host.tree_mut(|tree| tree.put_file(replaced_present(), "old hook\n", HOOK_MODE));
        let shared = Rc::clone(&state);
        host.handle(Box::new(move |tree, argv, _| {
            let mut inner = shared.borrow_mut();
            let words: Vec<&str> = argv.to_vec();
            match words.as_slice() {
                ["stat", "--format", _, path] => Some(stat(&inner, tree, path)),
                ["snapper", "--config", config, ..] => Some(Output::ok(match *config {
                    "root" => "17\n",
                    _ => "18\n",
                })),
                ["chown", rest @ ..] => {
                    let (owner, path) = (rest[rest.len() - 2], rest[rest.len() - 1]);
                    let (uid, gid) = owner.split_once(':')?;
                    inner
                        .owners
                        .insert(path.to_owned(), (uid.parse().ok()?, gid.parse().ok()?));
                    Some(Output::ok(""))
                }
                ["ln", .., target, link] => {
                    tree.put_file(*link, target.as_bytes().to_vec(), 0o777);
                    Some(Output::ok(""))
                }
                ["rmdir", directory] => Some(
                    if tree.is_dir(Path::new(directory))
                        && tree.names_in(Path::new(directory)).is_empty()
                    {
                        tree.remove(Path::new(directory));
                        Output::ok("")
                    } else {
                        Output::failed(1, "rmdir: failed to remove: Directory not empty")
                    },
                ),
                ["readlink", link] => Some(match tree.file(Path::new(link)) {
                    Some(target) => Output::ok(target.to_vec()),
                    None => Output::failed(1, ""),
                }),
                ["rachi", "module", "list", "--json"] => {
                    let modules: Vec<serde_json::Value> = inner
                        .modules
                        .iter()
                        .map(|address| {
                            serde_json::json!({
                                "address": address,
                                "enabled": inner.modules_on.contains(address),
                            })
                        })
                        .collect();
                    Some(Output::ok(
                        serde_json::json!({ "modules": modules }).to_string(),
                    ))
                }
                ["rachi", "module", "enable", address] => {
                    inner.modules_on.insert((*address).to_owned());
                    Some(Output::ok(""))
                }
                ["rachi", "module", "disable", address] => {
                    inner.modules_on.remove(*address);
                    Some(Output::ok(""))
                }
                ["systemctl", "--global", "is-enabled", unit] => {
                    Some(if inner.global_units_on.contains(*unit) {
                        Output::ok("enabled\n")
                    } else {
                        Output::failed(1, "disabled")
                    })
                }
                ["systemctl", "--global", "enable", unit] => {
                    inner.global_units_on.insert((*unit).to_owned());
                    Some(Output::ok(""))
                }
                ["systemctl", "--global", "disable", unit] => {
                    inner.global_units_on.remove(*unit);
                    Some(Output::ok(""))
                }
                ["systemctl", "is-enabled", unit] => Some(if inner.enabled.contains(*unit) {
                    Output::ok("enabled\n")
                } else {
                    Output::failed(1, "disabled")
                }),
                ["systemctl", "enable", unit] => {
                    inner.enabled.insert((*unit).to_owned());
                    Some(Output::ok(""))
                }
                ["systemctl", "disable", unit] => {
                    inner.enabled.remove(*unit);
                    Some(Output::ok(""))
                }
                ["pacman", "--query", "--explicit"] => {
                    Some(Output::ok(listing(&inner.installed, Some(&inner.explicit))))
                }
                ["pacman", "--query"] => Some(Output::ok(listing(&inner.installed, None))),
                ["pgrep", "--exact", "pacman"] => Some(Output::failed(1, "")),
                ["pacman", "--remove", ..]
                    if tree.exists(&SystemPaths::default().package_db_lock()) =>
                {
                    Some(Output::failed(
                        1,
                        "error: could not lock database: File exists",
                    ))
                }
                ["pacman", "--sync", ..] if !inner.cut.is_empty() => {
                    tree.put_file(SystemPaths::default().package_db_lock(), "", 0o644);
                    for name in std::mem::take(&mut inner.cut) {
                        inner.installed.insert(name.clone(), VERSION.to_owned());
                        inner.explicit.insert(name);
                    }
                    Some(Output::failed(1, "the power went"))
                }
                ["pacman", "--sync", rest @ ..] => {
                    for name in names_of(rest) {
                        install(&mut inner, tree, name);
                    }
                    Some(Output::ok(""))
                }
                ["pacman", "--remove", rest @ ..] => {
                    Some(remove(&mut inner, tree, &names_of(rest)))
                }
                _ => inner
                    .firmware
                    .as_mut()
                    .and_then(|firmware| firmware.answer(tree, &words)),
            }
        }));
        Self { host, state }
    }

    /// The machine has the firmware menu of a GRUB install on UEFI and the
    /// files the takeover reads.
    pub fn with_uefi_grub(self) -> Self {
        self.state.borrow_mut().firmware = Some(Firmware::theirs());
        self.host.tree_mut(lay_boot_files);
        self
    }

    pub fn firmware(&self) -> Firmware {
        self.state
            .borrow()
            .firmware
            .clone()
            .expect("a UEFI machine")
    }

    /// `name version` lines, sorted, as `pacman --query` prints them.
    pub fn installed(&self) -> Vec<String> {
        let inner = self.state.borrow();
        listing(&inner.installed, None)
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// A module the machine has; it starts off.
    pub fn with_module(self, address: &str) -> Self {
        self.state.borrow_mut().modules.insert(address.to_owned());
        self
    }

    pub fn turn_module_on(&self, address: &str) {
        let mut inner = self.state.borrow_mut();
        inner.modules.insert(address.to_owned());
        inner.modules_on.insert(address.to_owned());
    }

    pub fn module_on(&self, address: &str) -> bool {
        self.state.borrow().modules_on.contains(address)
    }

    pub fn turn_global_unit_on(&self, unit: &str) {
        self.state
            .borrow_mut()
            .global_units_on
            .insert(unit.to_owned());
    }

    pub fn global_unit_on(&self, unit: &str) -> bool {
        self.state.borrow().global_units_on.contains(unit)
    }

    pub fn enabled(&self, unit: &str) -> bool {
        self.state.borrow().enabled.contains(unit)
    }

    pub fn owner_of(&self, path: &str) -> Option<(u32, u32)> {
        self.state.borrow().owners.get(path).copied()
    }

    /// From now on removing `name` is refused, as when something depends on it.
    pub fn refuse_removal_of(&self, name: &str) {
        self.state.borrow_mut().refused.insert(name.to_owned());
    }

    /// The next install stops half way: only `arrived` is installed, each
    /// marked explicit, as a pacman that lost its power leaves it.
    pub fn cut_the_next_install(&self, arrived: &[&str]) {
        self.state.borrow_mut().cut = arrived.iter().map(|name| (*name).to_owned()).collect();
    }

    pub fn allow_removals(&self) {
        self.state.borrow_mut().refused.clear();
    }

    /// The package lists of every removal call that succeeded.
    pub fn removals(&self) -> Vec<Vec<String>> {
        self.state.borrow().removals.clone()
    }
}

/// The package names of a `pacman` call: what is not a flag or the value of
/// `--overwrite`, `--config` and `--hookdir`.
fn names_of<'call>(arguments: &[&'call str]) -> Vec<&'call str> {
    let mut names = Vec::new();
    let mut skip_next = false;
    for word in arguments {
        if skip_next {
            skip_next = false;
        } else if matches!(*word, "--overwrite" | "--config" | "--hookdir") {
            skip_next = true;
        } else if !word.starts_with("--") {
            names.push(*word);
        }
    }
    names
}

fn listing(installed: &BTreeMap<String, String>, only: Option<&BTreeSet<String>>) -> String {
    installed
        .iter()
        .filter(|(name, _)| only.is_none_or(|set| set.contains(*name)))
        .map(|(name, version)| format!("{name} {version}\n"))
        .collect()
}

fn stat(state: &State, tree: &rachi_host::FakeTree, path: &str) -> Output {
    if !tree.exists(Path::new(path)) {
        return Output::failed(1, "no such file");
    }
    let mode = tree.mode(Path::new(path)).unwrap_or(0o755);
    let home = path.starts_with("/home/alice");
    let default = if home { (1000, 1000) } else { (0, 0) };
    let (uid, gid) = state.owners.get(path).copied().unwrap_or(default);
    Output::ok(format!("{mode:o} {uid} {gid}\n"))
}

/// The package `rachi` brings its own copy of the hook (over the old one)
/// and the modules config.
fn install(state: &mut State, tree: &mut rachi_host::FakeTree, name: &str) {
    state.installed.insert(name.to_owned(), VERSION.to_owned());
    state.explicit.insert(name.to_owned());
    if name == "swaybg" {
        state
            .installed
            .insert(SWAYBG_DEPENDENCY.to_owned(), VERSION.to_owned());
    }
    if name == "rachi" {
        tree.put_file(replaced_present(), "new hook\n", 0o644);
        tree.put_file(replaced_absent(), "modules\n", 0o644);
        state.owners.insert(replaced_present(), (0, 0));
    }
}

fn remove(state: &mut State, tree: &mut rachi_host::FakeTree, names: &[&str]) -> Output {
    let dependency_stays =
        state.installed.contains_key(SWAYBG_DEPENDENCY) && !names.contains(&SWAYBG_DEPENDENCY);
    if dependency_stays && names.contains(&"swaybg") {
        return Output::failed(
            1,
            format!(
                "error: failed to prepare transaction: swaybg is required by {SWAYBG_DEPENDENCY}"
            ),
        );
    }
    if let Some(blocked) = names.iter().find(|name| state.refused.contains(**name)) {
        return Output::failed(
            1,
            format!(
                "error: failed to prepare transaction: {blocked} is required by nothing-we-know"
            ),
        );
    }
    for name in names {
        state.installed.remove(*name);
        state.explicit.remove(*name);
        if *name == "rachi" {
            tree.remove(Path::new(&replaced_present()));
            tree.remove(Path::new(&replaced_absent()));
        }
    }
    state
        .removals
        .push(names.iter().map(|name| (*name).to_owned()).collect());
    Output::ok("")
}
