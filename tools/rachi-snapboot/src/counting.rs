//! The boot counter on the boot partition.

use std::path::Path;

use rachi_boot::counter::{Counter, DIRECTORY, Start, file_name};
use rachi_host::{Host, Result};

fn read<H: Host>(host: &mut H, directory: &Path) -> Result<Counter> {
    Ok(Counter::read(host.list(directory)?.unwrap_or_default()))
}

/// Leaves `name` as the only counter. What goes first are the others, so a
/// power cut in the middle leaves the one that counts.
fn settle<H: Host>(host: &mut H, directory: &Path, counter: &Counter, name: &str) -> Result<()> {
    for stale in &counter.stale {
        host.remove(&directory.join(stale))?;
    }
    let target = directory.join(name);
    match counter.file() {
        Some(file) if file == name => Ok(()),
        Some(file) => host.rename(&directory.join(file), &target),
        None => host.write_atomic(&target, b"", 0o644),
    }
}

/// Counts a start of the usual system. `boot` is where the boot partition is
/// mounted.
pub fn count<H: Host>(host: &mut H, boot: &Path) -> Result<Start> {
    let directory = boot.join(DIRECTORY);
    let counter = read(host, &directory)?;
    let start = counter.start();
    if let Start::Counted { left } = start {
        settle(host, &directory, &counter, &file_name(left))?;
    }
    Ok(start)
}

/// Puts the counter back to the full number; `false` when it was there.
pub fn confirm<H: Host>(host: &mut H, boot: &Path) -> Result<bool> {
    let directory = boot.join(DIRECTORY);
    let counter = read(host, &directory)?;
    let Some(name) = counter.confirmed() else {
        return Ok(false);
    };
    settle(host, &directory, &counter, &name)?;
    Ok(true)
}
