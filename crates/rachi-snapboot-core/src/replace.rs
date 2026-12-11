//! A snapshot in place of the root, for this start only: read only, under an
//! overlay in memory.

use std::path::PathBuf;

use rachi_host::{Host, HostError, Result};
use rachi_paths::SystemPaths;
use rachi_snap::btrfs::good;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Why a snapshot was started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// The usual system was started the full number of times in vain.
    Bootcount,
    /// A person chose it in the menu.
    Chosen,
}

/// The file that tells everybody the system runs from a snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Flag {
    pub snapshot: u32,
    pub reason: Reason,
}

/// The snapshot the running system was started from, if it was. A flag that
/// cannot be read is an error: the caller must not take the system for the
/// usual one.
pub fn started_from<H: Host + ?Sized>(host: &mut H, paths: &SystemPaths) -> Result<Option<Flag>> {
    host.read(&paths.snapboot_flag())?
        .map(|json| serde_json::from_slice(&json))
        .transpose()
        .map_err(|cause| HostError::new("read which snapshot was started", cause))
}

struct Places {
    lower: PathBuf,
    memory: PathBuf,
}

impl Places {
    fn of(paths: &SystemPaths) -> Self {
        let directory = paths.runtime_dir().join("snapshot-root");
        Self {
            lower: directory.join("lower"),
            memory: directory.join("memory"),
        }
    }
}

fn text(path: &std::path::Path) -> String {
    path.display().to_string()
}

fn mount<H: Host>(host: &mut H, kind: &str, options: &str, what: &str, at: &str) -> Result<()> {
    let argv = ["mount", "-t", kind, "-o", options, what, at];
    host.run(&argv, None)?.checked(&argv).map(|_| ())
}

/// The newest good snapshot of the file system on `device` that the running
/// kernel can start.
pub fn last_good<H: Host>(host: &mut H, paths: &SystemPaths, device: &str) -> Result<Option<u32>> {
    let release = host
        .read(&paths.kernel_release())?
        .map(|release| String::from_utf8_lossy(&release).trim().to_owned())
        .ok_or_else(|| HostError::new("read the kernel release", "there is none"))?;
    let top_level = paths.top_level_mount();
    host.create_dir(&top_level)?;
    let at = text(&top_level);
    mount(host, "btrfs", "ro,subvolid=5", device, &at)?;
    let found = good::newest_good(host, &top_level, &release);
    let argv = ["umount", at.as_str()];
    host.run(&argv, None)?.checked(&argv)?;
    found
}

/// Puts the snapshot where the root will be mounted from. The service
/// manager has read its units already, so it is told to read them again.
pub fn start_from<H: Host>(
    host: &mut H,
    paths: &SystemPaths,
    device: &str,
    flag: Flag,
) -> Result<()> {
    let Places { lower, memory } = Places::of(paths);
    let (upper, work) = (memory.join("upper"), memory.join("work"));
    host.create_dir(&lower)?;
    host.create_dir(&memory)?;
    let subvolume = format!("ro,subvol={}", good::subvolume_of(flag.snapshot));
    mount(host, "btrfs", &subvolume, device, &text(&lower))?;
    mount(host, "tmpfs", "mode=755", "tmpfs", &text(&memory))?;
    host.create_dir(&upper)?;
    host.create_dir(&work)?;

    let units = paths.runtime_units_dir();
    let options = format!(
        "lowerdir={},upperdir={},workdir={}",
        lower.display(),
        upper.display(),
        work.display()
    );
    host.write_atomic(
        &units.join("sysroot.mount.d/10-rachi-snapshot.conf"),
        format!("[Mount]\nWhat=overlay\nType=overlay\nOptions=\nOptions={options}\n").as_bytes(),
        0o644,
    )?;
    // The table of the snapshot describes the root it was taken of: with its
    // options the overlay cannot be mounted again.
    let flag_file = paths.snapboot_flag();
    host.write_atomic(
        &units.join("systemd-remount-fs.service.d/10-rachi-snapshot.conf"),
        format!("[Unit]\nConditionPathExists=!{}\n", flag_file.display()).as_bytes(),
        0o644,
    )?;
    let json =
        serde_json::to_vec(&flag).map_err(|cause| HostError::new("write the flag", cause))?;
    host.write_atomic(&paths.snapboot_flag(), &json, 0o644)?;
    let argv = ["systemctl", "daemon-reload"];
    host.run(&argv, None)?.checked(&argv).map(|_| ())
}
