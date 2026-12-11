//! What happens in the initramfs between the opened disk and the root.
//!
//! Nothing here may keep a system from starting: whatever fails, the usual
//! root is mounted as if this program were not there.

use rachi_boot::counter::Start;
use rachi_host::{Host, HostError, Result};
use rachi_paths::SystemPaths;
use rachi_snap::btrfs::good;

use crate::counting;
use crate::replace::{self, Flag, Reason};

/// On the command line of the menu entry that starts the last good snapshot.
pub const LAST_GOOD: &str = "rachi.boot=last-good";
/// The boot partition may appear later than the one with the root.
const DEVICE_WAIT: &str = "--timeout=5";

/// What the kernel was asked to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The device with the root.
    pub device: String,
    pub root: AskedRoot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskedRoot {
    Usual,
    LastGood,
    Snapshot(u32),
}

fn device_path(root: &str) -> String {
    for (tag, directory) in [
        ("UUID=", "by-uuid"),
        ("LABEL=", "by-label"),
        ("PARTUUID=", "by-partuuid"),
    ] {
        if let Some(value) = root.strip_prefix(tag) {
            return format!("/dev/disk/{directory}/{value}");
        }
    }
    root.to_owned()
}

impl Asked {
    /// As the kernel does, the last of several values counts.
    pub fn parse(command_line: &str) -> Option<Self> {
        let words = || command_line.split_whitespace();
        let device = words()
            .filter_map(|word| word.strip_prefix("root="))
            .next_back()?;
        let snapshot = words()
            .filter_map(|word| word.strip_prefix("rootflags="))
            .next_back()
            .and_then(|flags| {
                flags
                    .split(',')
                    .filter_map(|flag| flag.strip_prefix("subvol="))
                    .next_back()
            })
            .and_then(good::number_in);
        let root = match snapshot {
            Some(number) => AskedRoot::Snapshot(number),
            None if words().any(|word| word == LAST_GOOD) => AskedRoot::LastGood,
            None => AskedRoot::Usual,
        };
        Some(Self {
            device: device_path(device),
            root,
        })
    }
}

/// How this start goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Usual {
        left: u32,
    },
    Replaced(Flag),
    /// A snapshot was wanted and there is none to start: the usual root.
    NoGoodSnapshot,
}

fn count<H: Host>(host: &mut H, paths: &SystemPaths) -> Result<Start> {
    let record = paths.boot_partition_record();
    let device = host
        .read(&record)?
        .map(|device| String::from_utf8_lossy(&device).trim().to_owned())
        .ok_or_else(|| HostError::new("find the boot partition", "it is not recorded"))?;
    let argv = ["udevadm", "wait", DEVICE_WAIT, device.as_str()];
    host.query(&argv)?.checked(&argv)?;
    let directory = paths.runtime_dir().join("boot-partition");
    host.create_dir(&directory)?;
    let at = directory.display().to_string();
    let argv = ["mount", "-t", "vfat", device.as_str(), at.as_str()];
    host.run(&argv, None)?.checked(&argv)?;
    let start = counting::count(host, &directory);
    let argv = ["umount", at.as_str()];
    host.run(&argv, None)?.checked(&argv)?;
    start
}

pub fn run<H: Host>(host: &mut H, paths: &SystemPaths) -> Result<Outcome> {
    let command_line = host.read(&paths.kernel_command_line())?.unwrap_or_default();
    let asked = Asked::parse(&String::from_utf8_lossy(&command_line))
        .ok_or_else(|| HostError::new("read the command line", "it names no root"))?;
    let (snapshot, reason) = match asked.root {
        AskedRoot::Snapshot(number) => (Some(number), Reason::Chosen),
        AskedRoot::LastGood => (
            replace::last_good(host, paths, &asked.device)?,
            Reason::Chosen,
        ),
        AskedRoot::Usual => match count(host, paths)? {
            Start::Counted { left } => return Ok(Outcome::Usual { left }),
            Start::Exhausted => (
                replace::last_good(host, paths, &asked.device)?,
                Reason::Bootcount,
            ),
        },
    };
    let Some(snapshot) = snapshot else {
        return Ok(Outcome::NoGoodSnapshot);
    };
    let flag = Flag { snapshot, reason };
    replace::start_from(host, paths, &asked.device, flag)?;
    Ok(Outcome::Replaced(flag))
}
