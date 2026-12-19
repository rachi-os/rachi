//! A system in a temporary directory for the tests of the binary: the
//! snapshots in memory, the commands answered from files, the uid chosen.

#![allow(dead_code)]

#[path = "../../../../tests/support/isolation.rs"]
pub mod bus;
pub mod daemon;
pub mod idle;
pub mod layout;
pub mod lock;
pub mod notify;
pub mod notify_bus;
pub mod plugin;
pub mod quickshell;
pub mod wm;

#[path = "../../../../crates/rachi-wallpaper-net/tests/support/server.rs"]
pub mod server;

#[path = "../../src/adopt/errors.rs"]
mod adopt_errors;

#[path = "../../src/notify/errors.rs"]
mod notify_errors;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rachi_agent::ErrorCatalog;
use tempfile::TempDir;

pub const ROOT_UID: &str = "0";
pub const USER_UID: &str = "1000";

pub struct Sandbox {
    directory: TempDir,
}

fn collect(directory: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, found);
        } else {
            found.insert(path.clone(), fs::read(&path).unwrap());
        }
    }
}

impl Sandbox {
    pub fn new() -> Self {
        let sandbox = Self {
            directory: TempDir::new().unwrap(),
        };
        sandbox.reply("systemctl", "[]");
        sandbox.reply("df", "1B-blocks Avail\n1000 900\n");
        sandbox.reply("journalctl", "");
        sandbox
    }

    pub fn root(&self) -> PathBuf {
        self.directory.path().join("root")
    }

    pub fn put(&self, relative: &str, content: &str) {
        let file = self.root().join(relative);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    /// What every command named `program` prints from now on.
    pub fn reply(&self, program: &str, stdout: &str) {
        self.put(&format!("sandbox/replies/{program}"), stdout);
    }

    /// The machine was started again.
    pub fn reboot(&self) {
        self.put("sandbox/boot-id", "another-boot\n");
    }

    /// The user database of the system names this sandbox's home directory
    /// as the home of root.
    pub fn name_home_in_user_database(&self) {
        let home = self.directory.path().join("home");
        let line = format!("root:x:0:0::{}:/usr/bin/bash\n", home.display());
        self.put("etc/passwd", &line);
    }

    pub fn write_user_config(&self, text: &str) {
        let file = self
            .directory
            .path()
            .join("home/.config/rachi/snapshots.toml");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// The `modules.toml` of the user's list.
    pub fn write_user_modules(&self, text: &str) {
        let file = self
            .directory
            .path()
            .join("home/.config/rachi/modules.toml");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// A file under the home directory the sandbox gives the user.
    pub fn put_in_home(&self, relative: &str, content: &str) {
        let file = self.home().join(relative);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    /// The xkb data of the fixture of `rachi-xkb` (three layouts) as the system's own.
    pub fn put_xkb_fixture(&self) {
        let xkb_dir = rachi_paths::SystemPaths::new("/").xkb_dir();
        let relative = xkb_dir.strip_prefix("/").expect("an absolute path");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/rachi-xkb/fixture/root")
            .join(relative);
        for file in ["rules/base.lst", "symbols/us", "symbols/ru", "symbols/de"] {
            let text = fs::read_to_string(fixture.join(file)).unwrap();
            self.put(&format!("{}/{file}", relative.display()), &text);
        }
    }

    /// The home directory the sandbox gives the user.
    pub fn home(&self) -> PathBuf {
        self.directory.path().join("home")
    }

    /// An Arch system as archinstall leaves it: btrfs on LUKS with our subvolume names, GRUB, KDE,
    /// with the answers of the commands the probe of `rachi adopt` asks.
    pub fn an_arch_machine(&self) {
        self.put("etc/os-release", "NAME=\"Arch Linux\"\nID=arch\n");
        self.put("boot/EFI/GRUB/grubx64.efi", "");
        self.put("usr/share/wayland-sessions/plasma.desktop", "");
        self.reply("findmnt", "btrfs /dev/mapper/cryptroot\n");
        self.reply(
            "btrfs",
            "ID 256 gen 20 top level 5 path @\nID 257 gen 20 top level 5 path @home\nID 258 gen 18 top level 5 path @snapshots\n",
        );
        self.reply("lsblk", "crypt\npart\ndisk\n");
        self.reply("systemctl", "sddm.service\n");
        self.reply("pacman", "linux\nbase\nplasma-desktop\n");
    }

    /// The same machine, but another system by its `ID`.
    pub fn a_machine_with_id(&self, id: &str) {
        self.an_arch_machine();
        self.put("etc/os-release", &format!("ID={id}\n"));
    }

    pub fn state_file(&self) -> PathBuf {
        self.root().join("var/lib/rachi/tx/current.json")
    }

    /// Every file under the root with its content.
    pub fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        collect(&self.root(), &mut found);
        found
    }

    pub fn command(&self, uid: &str, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
        command
            .args(arguments)
            .arg("--root")
            .arg(self.root())
            .args(["--fs", "mem", "--euid", uid])
            .env("HOME", self.directory.path().join("home"))
            .env(
                "XDG_CONFIG_HOME",
                self.directory.path().join("home/.config"),
            )
            .env(
                "XDG_DATA_HOME",
                self.directory.path().join("home/.local/share"),
            )
            .env(
                "XDG_STATE_HOME",
                self.directory.path().join("home/.local/state"),
            )
            .env_remove("XDG_RUNTIME_DIR")
            .env("LANG", "C")
            .env("LC_ALL", "C");
        command
    }

    pub fn rachi_as(&self, uid: &str, arguments: &[&str]) -> Output {
        self.command(uid, arguments)
            .arg("--json")
            .output()
            .expect("rachi starts")
    }

    /// As root, with the output a person reads.
    pub fn rachi_plain(&self, arguments: &[&str]) -> Output {
        self.command(ROOT_UID, arguments)
            .output()
            .expect("rachi starts")
    }

    /// As root.
    pub fn rachi(&self, arguments: &[&str]) -> Output {
        self.rachi_as(ROOT_UID, arguments)
    }
}

pub fn catalog() -> ErrorCatalog {
    ErrorCatalog::core()
        .with(rachi_config::ERRORS)
        .with(rachi_snap::errors::ALL)
        .with(rachi_snap::started::errors::ALL)
        .with(rachi_tx::errors::ALL)
        .with(rachi_module::errors::ALL)
        .with(rachi_plugin::errors::ALL)
        .with(rachi_pkg_core::errors::ALL)
        .with(adopt_errors::ALL)
        .with(rachi_wallpaper::ERRORS)
        .with(rachi_lock_core::errors::ALL)
        .with(notify_errors::ALL)
}

/// A copy of the fixture repository of `rachi-wallpaper`, which a `rachi wallpaper` command reads.
pub fn clone_of_fixture() -> (TempDir, PathBuf) {
    let guard = TempDir::new().unwrap();
    let root = guard.path().to_path_buf();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/rachi-wallpaper/tests/fixtures/repo");
    copy_tree(&fixture, &root);
    (guard, root)
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The screen previews the fixture objects lack, so that `maint publish` has both files of every object.
pub fn add_previews(clone: &Path) {
    let objects = clone.join("local/objects");
    for folder in fs::read_dir(objects).unwrap() {
        for file in fs::read_dir(folder.unwrap().path()).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "jpg") {
                let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                fs::write(
                    path.with_file_name(format!("{stem}.screen.webp")),
                    b"screen",
                )
                .unwrap();
            }
        }
    }
}
