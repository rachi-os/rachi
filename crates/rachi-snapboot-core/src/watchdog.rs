//! The deadline of a start: a hardware watchdog that nobody feeds. A start
//! that hangs, or a kernel that died, ends in a reset and is counted.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

use rachi_host::{Host, Result};
use rachi_paths::SystemPaths;

/// Longer than a slow disk needs to bring the system up.
const DEADLINE_SECONDS: u32 = 180;
/// A watchdog that cannot wait this long would reset healthy machines.
const SHORTEST_SECONDS: u32 = 60;
/// Any write starts the watchdog, this one lets it be stopped.
const START: &[u8] = b"1";
const STOP: &[u8] = b"V";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Armed {
    /// Seconds until the reset.
    Yes(u32),
    /// The machine has no watchdog.
    Missing,
    /// It has one that resets too early to be of use, or does not say when.
    TooShort,
}

/// Sets the deadline and says whether the watchdog can be started with it.
pub fn prepare<H: Host>(host: &mut H, paths: &SystemPaths) -> Result<Armed> {
    let device = paths.watchdog();
    if !host.exists(&device)? {
        return Ok(Armed::Missing);
    }
    let seconds = DEADLINE_SECONDS.to_string();
    let name = device.display().to_string();
    // A watchdog that does not take this value keeps its own, read below.
    host.run(&["wdctl", "--settimeout", &seconds, &name], None)?;
    let timeout = host.read(&paths.watchdog_timeout())?.unwrap_or_default();
    Ok(match String::from_utf8_lossy(&timeout).trim().parse() {
        Ok(seconds) if seconds >= SHORTEST_SECONDS => Armed::Yes(seconds),
        _ => Armed::TooShort,
    })
}

fn tell(device: &Path, word: &[u8]) -> io::Result<()> {
    OpenOptions::new().write(true).open(device)?.write_all(word)
}

pub fn start(paths: &SystemPaths) -> io::Result<()> {
    tell(&paths.watchdog(), START)
}

/// A machine without a watchdog has nothing to stop.
pub fn stop(paths: &SystemPaths) -> io::Result<()> {
    match tell(&paths.watchdog(), STOP) {
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
