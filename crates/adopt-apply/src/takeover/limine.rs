//! The step `install_limine`: Limine's EFI program goes into a directory of
//! its own on the boot partition, its menu next to the boot partition's root,
//! and the firmware gets an entry for it that is not yet in the boot order.

use std::path::Path;

use rachi_boot::{BootLayout, BootScheme, limine};
use rachi_host::Host;
use serde_json::{Value, json};

use super::{BOOT_LABEL, failure, journal_new_file, refuse_taken};
use crate::error::Result;
use crate::step_run::StepRun;

const DIRECTORY: &str = "EFI/rachi/limine";
const LOADER_FILE: &str = "BOOTX64.EFI";
const MENU_TIMEOUT: u32 = 3;
const MENU_ENTRY: &str = "RachiOS";

pub(crate) fn run(host: &mut dyn Host, run: &StepRun<'_>, esp: &Path) -> Result<Value> {
    let layout = BootLayout::of(BootScheme::Uefi);
    let loader = esp.join(DIRECTORY).join(LOADER_FILE);
    let menu = esp.join(&layout.loader_config);
    refuse_taken(host, &loader)?;
    refuse_taken(host, &menu)?;
    let program = host.read(&run.paths.limine_loader())?.ok_or_else(|| {
        failure(
            "read the boot loader",
            "the package `limine` is not installed",
        )
    })?;

    journal_new_file(host, run, &loader, Some(esp))?;
    host.write_atomic(&loader, &program, 0o755)?;
    journal_new_file(host, run, &menu, None)?;
    host.write_atomic(&menu, menu_text(&layout).as_bytes(), 0o644)?;

    let (disk, partition) = partition_of(host, esp)?;
    run.progress(host, json!({ "boot_entry": { "label": BOOT_LABEL } }))?;
    let firmware_path = format!("\\{}\\{LOADER_FILE}", DIRECTORY.replace('/', "\\"));
    let argv = [
        "efibootmgr",
        "--create-only",
        "--disk",
        disk.as_str(),
        "--part",
        partition.as_str(),
        "--label",
        BOOT_LABEL,
        "--loader",
        firmware_path.as_str(),
    ];
    host.run(&argv, None)?.checked(&argv)?;
    Ok(json!({ "loader": loader, "menu": menu, "disk": disk, "partition": partition }))
}

fn menu_text(layout: &BootLayout) -> String {
    limine::render(&limine::Config {
        timeout: MENU_TIMEOUT,
        serial: false,
        entries: vec![
            limine::Entry {
                name: MENU_ENTRY.to_owned(),
                boot: layout.entry(""),
            },
            layout.last_good_entry(""),
        ],
    })
}

/// The disk and the number of the partition the boot partition is mounted from.
fn partition_of(host: &mut dyn Host, esp: &Path) -> Result<(String, String)> {
    let mount = esp.to_string_lossy();
    let find = [
        "findmnt",
        "--noheadings",
        "--output",
        "SOURCE",
        "--target",
        &mount,
    ];
    let device = host.query(&find)?.checked(&find)?.stdout_text();
    let device = device.trim();
    let ask = [
        "lsblk",
        "--noheadings",
        "--paths",
        "--output",
        "PKNAME,PARTN",
        device,
    ];
    let answer = host.query(&ask)?.checked(&ask)?.stdout_text();
    let mut words = answer.split_whitespace();
    match (words.next(), words.next()) {
        (Some(disk), Some(number)) => Ok((disk.to_owned(), number.to_owned())),
        _ => Err(failure(
            "find the boot partition",
            format!("{device} is not a partition of a disk"),
        )),
    }
}
