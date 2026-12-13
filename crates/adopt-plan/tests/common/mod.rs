#![allow(dead_code)]

use adopt_plan::{
    AdoptFacts, AdoptWanted, Bootloader, BootloaderFacts, EspFacts, Firmware, OsRelease, RootFacts,
    RootFilesystem,
};
use rachi_paths::SystemPaths;

pub fn wanted() -> AdoptWanted {
    AdoptWanted::arch(&SystemPaths::default())
}

/// The wish of a build that applies the takeover.
pub fn wanted_with_takeover() -> AdoptWanted {
    AdoptWanted {
        bootloader_takeover: true,
        ..wanted()
    }
}

pub fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// A stock Arch machine on btrfs with our subvolume names, GRUB, no LUKS.
pub fn arch_btrfs() -> AdoptFacts {
    AdoptFacts {
        os_release: OsRelease {
            id: "arch".to_owned(),
            id_like: Vec::new(),
            version_id: None,
        },
        rachi_record_present: false,
        root: RootFacts {
            filesystem: RootFilesystem::Btrfs,
            subvolumes: strings(&["@", "@home", "@snapshots"]),
            on_luks: false,
        },
        boot: BootloaderFacts {
            firmware: Firmware::Uefi,
            esp: Some(EspFacts {
                mount: "/boot".to_owned(),
                device: "/dev/vda1".to_owned(),
                filesystem: "vfat".to_owned(),
                size_bytes: 1 << 30,
                free_bytes: 900 << 20,
            }),
            bootloader: Bootloader::Grub,
        },
        secure_boot: false,
        snapper_root_config: false,
        display_manager: Some("sddm.service".to_owned()),
        wayland_sessions: strings(&["plasma"]),
        packages: strings(&["base", "linux", "niri"]),
        present_files: Vec::new(),
    }
}

pub fn with_distribution(id: &str, id_like: &[&str]) -> AdoptFacts {
    let mut facts = arch_btrfs();
    facts.os_release.id = id.to_owned();
    facts.os_release.id_like = strings(id_like);
    facts
}

/// A path of the machine under test, relative to its root.
pub fn at(relative: &str) -> std::path::PathBuf {
    SystemPaths::default().root().join(relative)
}
