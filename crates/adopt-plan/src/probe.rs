//! Reads the facts of a machine through the host. Nothing here decides
//! anything; the parsing is in small functions of text so a recorded output
//! of a tool tests them.

use std::path::Path;

use rachi_host::{Host, HostError, Result};
use rachi_paths::SystemPaths;

use crate::facts::{
    AdoptFacts, Bootloader, BootloaderFacts, EspFacts, Firmware, OsRelease, RootFacts,
    RootFilesystem,
};
use crate::wanted::AdoptWanted;

const EFI_DIRECTORY: &str = "EFI";
const DISPLAY_MANAGER_ALIAS: &str = "display-manager.service";
const SESSION_SUFFIX: &str = ".desktop";

/// Asks the machine for everything `plan` looks at. `wanted` says which of
/// the files to be laid are to be looked for.
///
/// An error means a request could not be made (the tool is missing, the
/// caller is not root); a thing that is simply not there is a fact.
pub fn probe(host: &mut dyn Host, paths: &SystemPaths, wanted: &AdoptWanted) -> Result<AdoptFacts> {
    let os_release = read_os_release(host, paths)?;
    let rachi_record_present = host.exists(&paths.install_record())?;
    let root = read_root(host, paths)?;
    let boot = read_bootloader(host, paths)?;
    let secure_boot = read_secure_boot(host, paths)?;
    let snapper_root_config = host.exists(&paths.snapper_root_config())?;
    let display_manager = read_display_manager(host);
    let wayland_sessions = read_sessions(host, paths)?;
    let packages = read_packages(host)?;
    let present_files = present(host, &wanted.system_files)?;
    Ok(AdoptFacts {
        os_release,
        rachi_record_present,
        root,
        boot,
        secure_boot,
        snapper_root_config,
        display_manager,
        wayland_sessions,
        packages,
        present_files,
    })
}

fn read_os_release(host: &mut dyn Host, paths: &SystemPaths) -> Result<OsRelease> {
    let path = paths.os_release();
    let content = host
        .read(&path)?
        .ok_or_else(|| HostError::new(format!("read {}", path.display()), "no such file"))?;
    parse_os_release(&String::from_utf8_lossy(&content))
        .ok_or_else(|| HostError::new(format!("read {}", path.display()), "it has no ID"))
}

/// `ID`, `ID_LIKE` and `VERSION_ID` of an `os-release` text.
pub(crate) fn parse_os_release(text: &str) -> Option<OsRelease> {
    let field = |name: &str| {
        text.lines().find_map(|line| {
            let value = line.strip_prefix(name)?.strip_prefix('=')?;
            Some(value.trim().trim_matches(['"', '\'']).to_owned())
        })
    };
    Some(OsRelease {
        id: field("ID")?,
        id_like: field("ID_LIKE")
            .map(|like| like.split_whitespace().map(str::to_owned).collect())
            .unwrap_or_default(),
        version_id: field("VERSION_ID"),
    })
}

fn read_root(host: &mut dyn Host, paths: &SystemPaths) -> Result<RootFacts> {
    let target = paths.root().to_string_lossy().into_owned();
    let mount_argv = [
        "findmnt",
        "--nofsroot",
        "--noheadings",
        "--output",
        "FSTYPE,SOURCE",
        &target,
    ];
    let mount = host.query(&mount_argv)?.checked(&mount_argv)?;
    let (fstype, source) = parse_mount(&mount.stdout_text()).ok_or_else(|| {
        HostError::new(
            mount_argv.join(" "),
            "no file system is listed for the root",
        )
    })?;
    let filesystem = RootFilesystem::from_type(&fstype);
    let subvolumes = if filesystem == RootFilesystem::Btrfs {
        let argv = ["btrfs", "subvolume", "list", &target];
        let listing = host.query(&argv)?.checked(&argv)?;
        parse_subvolumes(&listing.stdout_text())
    } else {
        Vec::new()
    };
    let chain_argv = [
        "lsblk",
        "--list",
        "--inverse",
        "--noheadings",
        "--output",
        "TYPE",
        &source,
    ];
    let chain = host.query(&chain_argv)?.checked(&chain_argv)?;
    Ok(RootFacts {
        filesystem,
        subvolumes,
        on_luks: has_crypt_device(&chain.stdout_text()),
    })
}

/// The type and the source of the one line `findmnt` prints.
pub(crate) fn parse_mount(text: &str) -> Option<(String, String)> {
    let mut fields = text.split_whitespace();
    Some((fields.next()?.to_owned(), fields.next()?.to_owned()))
}

/// The names in `btrfs subvolume list`, whose lines look like
/// `ID 256 gen 9 top level 5 path @home`.
pub(crate) fn parse_subvolumes(text: &str) -> Vec<String> {
    let mut names: Vec<String> = text
        .lines()
        .filter_map(|line| line.split_once(" path "))
        .map(|(_, path)| path.trim().trim_start_matches('/').to_owned())
        .collect();
    names.sort();
    names
}

/// Whether the device types `lsblk --inverse` lists, from the root device
/// down to the disk, include a dm-crypt one.
pub(crate) fn has_crypt_device(text: &str) -> bool {
    text.lines().any(|line| line.trim() == "crypt")
}

fn read_bootloader(host: &mut dyn Host, paths: &SystemPaths) -> Result<BootloaderFacts> {
    let firmware = if host.exists(&paths.efi_interface())? {
        Firmware::Uefi
    } else {
        Firmware::Bios
    };
    for candidate in paths.esp_candidates() {
        if let Some(entries) = host.list(&candidate.join(EFI_DIRECTORY))? {
            return Ok(BootloaderFacts {
                firmware,
                esp: read_esp(host, &candidate)?,
                bootloader: loader_in(&entries),
            });
        }
    }
    let bootloader = if host.exists(&paths.grub_dir())? {
        Bootloader::Grub
    } else {
        Bootloader::Unknown
    };
    Ok(BootloaderFacts {
        firmware,
        esp: None,
        bootloader,
    })
}

/// The mount `findmnt` knows at `mount`; `None` when it is a directory of
/// another file system and no mount of its own.
fn read_esp(host: &mut dyn Host, mount: &Path) -> Result<Option<EspFacts>> {
    let target = mount.to_string_lossy().into_owned();
    let argv = [
        "findmnt",
        "--target",
        &target,
        "--bytes",
        "--noheadings",
        "--output",
        "TARGET,SOURCE,FSTYPE,SIZE,AVAIL",
    ];
    let output = host.query(&argv)?;
    if !output.success() {
        return Ok(None);
    }
    let Some(mut esp) = parse_esp(&output.stdout_text()).filter(|esp| esp.mount == target) else {
        return Ok(None);
    };
    if let Some(partition) = partition_size(host, &esp.device)? {
        esp.size_bytes = partition;
    }
    Ok(Some(esp))
}

/// The size of the partition itself: the FAT file system on it is a few MiB
/// smaller, and the installer's minimum is a partition size. `None` when
/// `lsblk` does not know the device; the file system size stays then.
fn partition_size(host: &mut dyn Host, device: &str) -> Result<Option<u64>> {
    let argv = [
        "lsblk",
        "--bytes",
        "--nodeps",
        "--noheadings",
        "--output",
        "SIZE",
        device,
    ];
    let output = host.query(&argv)?;
    if !output.success() {
        return Ok(None);
    }
    Ok(output.stdout_text().trim().parse().ok())
}

/// The mount, device, type, size and free bytes of the one line `findmnt`
/// prints.
pub(crate) fn parse_esp(text: &str) -> Option<EspFacts> {
    let mut fields = text.split_whitespace();
    Some(EspFacts {
        mount: fields.next()?.to_owned(),
        device: fields.next()?.to_owned(),
        filesystem: fields.next()?.to_owned(),
        size_bytes: fields.next()?.parse().ok()?,
        free_bytes: fields.next()?.parse().ok()?,
    })
}

/// The loader that left a directory in `EFI` of the boot partition.
pub(crate) fn loader_in(entries: &[String]) -> Bootloader {
    let has = |name: &str| entries.iter().any(|entry| entry.eq_ignore_ascii_case(name));
    if has("limine") {
        Bootloader::Limine
    } else if has("systemd") {
        Bootloader::SystemdBoot
    } else if has("grub") {
        Bootloader::Grub
    } else {
        Bootloader::Unknown
    }
}

fn read_secure_boot(host: &mut dyn Host, paths: &SystemPaths) -> Result<bool> {
    let variable = host.read(&paths.secure_boot_variable())?;
    Ok(variable.is_some_and(|bytes| bytes.len() == 5 && bytes[4] == 1))
}

/// The display manager is an extra: a machine that cannot be asked has none
/// that matters to the plan.
fn read_display_manager(host: &mut dyn Host) -> Option<String> {
    let argv = [
        "systemctl",
        "show",
        "--property=Id",
        "--value",
        DISPLAY_MANAGER_ALIAS,
    ];
    let output = host.query(&argv).ok()?;
    let unit = output.stdout_text().trim().to_owned();
    (output.success() && !unit.is_empty() && unit != DISPLAY_MANAGER_ALIAS).then_some(unit)
}

fn read_sessions(host: &mut dyn Host, paths: &SystemPaths) -> Result<Vec<String>> {
    let names = host
        .list(&paths.wayland_sessions_dir())?
        .unwrap_or_default();
    Ok(names
        .iter()
        .filter_map(|name| name.strip_suffix(SESSION_SUFFIX))
        .map(str::to_owned)
        .collect())
}

fn read_packages(host: &mut dyn Host) -> Result<Vec<String>> {
    let argv = ["pacman", "--query", "--quiet"];
    let listing = host.query(&argv)?.checked(&argv)?;
    let mut names: Vec<String> = listing
        .stdout_text()
        .lines()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect();
    names.sort();
    Ok(names)
}

fn present(host: &mut dyn Host, files: &[String]) -> Result<Vec<String>> {
    let mut found = Vec::new();
    for file in files {
        if host.exists(file.as_ref())? {
            found.push(file.clone());
        }
    }
    Ok(found)
}
