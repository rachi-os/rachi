//! What is known of a machine before anything is decided: plain data, filled
//! by [`crate::probe`] on a real system and by hand in a test.

use schemars::JsonSchema;
use serde::Serialize;

/// The file system the root is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RootFilesystem {
    Btrfs,
    Ext4,
    Xfs,
    Other,
}

impl RootFilesystem {
    /// The kind a `findmnt` file system type name stands for.
    pub fn from_type(name: &str) -> Self {
        match name {
            "btrfs" => Self::Btrfs,
            "ext4" => Self::Ext4,
            "xfs" => Self::Xfs,
            _ => Self::Other,
        }
    }
}

/// The boot loader found on the machine; `Unknown` also covers "none found".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Bootloader {
    Grub,
    SystemdBoot,
    Limine,
    Unknown,
}

/// The fields of `os-release` that decide whether a system can be adopted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct OsRelease {
    pub id: String,
    pub id_like: Vec<String>,
    pub version_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RootFacts {
    pub filesystem: RootFilesystem,
    /// The names of the subvolumes, without a leading slash; empty unless
    /// the file system is btrfs.
    pub subvolumes: Vec<String>,
    /// Whether a dm-crypt device is in the chain under the root.
    pub on_luks: bool,
}

/// How the machine was started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Firmware {
    Uefi,
    Bios,
}

/// The boot partition as it is mounted: where, what it is and how full.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct EspFacts {
    pub mount: String,
    pub device: String,
    /// The file system type `findmnt` names, such as `vfat`.
    pub filesystem: String,
    /// The size of the partition (`lsblk`), the file system's when unknown.
    pub size_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct BootloaderFacts {
    pub firmware: Firmware,
    /// The boot partition: a mount that holds an `EFI` directory. `None` on
    /// a machine whose boot partition is not mounted, holds no `EFI`
    /// directory or is not a mount of its own.
    pub esp: Option<EspFacts>,
    pub bootloader: Bootloader,
}

/// Everything `plan` looks at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AdoptFacts {
    pub os_release: OsRelease,
    /// Whether the install record of RachiOS is already on the machine.
    pub rachi_record_present: bool,
    pub root: RootFacts,
    pub boot: BootloaderFacts,
    pub secure_boot: bool,
    pub snapper_root_config: bool,
    /// The display manager that starts the graphical session, such as
    /// `greetd.service`; `None` when there is none or it could not be asked.
    pub display_manager: Option<String>,
    /// The names of the Wayland sessions offered, without `.desktop`.
    pub wayland_sessions: Vec<String>,
    /// The names of the installed packages, sorted.
    pub packages: Vec<String>,
    /// Which of the files in [`crate::AdoptWanted::system_files`] are there.
    pub present_files: Vec<String>,
}
