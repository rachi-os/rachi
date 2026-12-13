//! `rachi-snapboot`: run by units of the initramfs and of the system, not by
//! people. What it did goes to the journal.

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rachi_host::{Host, RealHost};
use rachi_paths::SystemPaths;
use rachi_snap::btrfs::Btrfs;
use rachi_snapboot_core::initrd::{self, Outcome};
use rachi_snapboot_core::last_image::{self, Kernel, Renewed};
use rachi_snapboot_core::watchdog::{self, Armed};
use rachi_snapboot_core::{bless, replace};

#[derive(Parser)]
#[command(
    name = "rachi-snapboot",
    version,
    about = "Counts starts and puts the last good snapshot in place of a system that does not come up"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, Subcommand)]
enum Command {
    /// In the initramfs: count the start, choose the root, set the deadline
    Initrd,
    /// The system can be reached: stop the deadline
    Disarm,
    /// The start is confirmed: put the counter back, keep the system as good
    Bless,
    /// While the system is installed: the image of the last good system, of the kernel on the disk
    FirstImage,
    /// Before the system sleeps on the disk: refused while it runs from a snapshot
    MayHibernate,
}

fn say(text: impl std::fmt::Display) {
    eprintln!("{text}");
}

fn arm(host: &mut RealHost, paths: &SystemPaths) {
    match watchdog::prepare(host, paths) {
        Ok(Armed::Yes(seconds)) => match watchdog::start(paths) {
            Ok(()) => say(format!("the start has {seconds} seconds before a reset")),
            Err(cause) => say(format!("the watchdog was not started: {cause}")),
        },
        Ok(Armed::Missing) => say("no watchdog: a start that hangs is not reset"),
        Ok(Armed::TooShort) => say("the watchdog cannot wait long enough and is left alone"),
        Err(cause) => say(format!("the watchdog was not set: {cause}")),
    }
}

/// Never a failure: the usual root is mounted whatever happens here.
fn initrd(host: &mut RealHost, paths: &SystemPaths) -> ExitCode {
    match initrd::run(host, paths) {
        Ok(Outcome::Usual { left }) => {
            say(format!(
                "the usual system; unconfirmed starts left after this one: {left}"
            ));
        }
        Ok(Outcome::Replaced(flag)) => say(match flag.reason {
            replace::Reason::Bootcount => format!(
                "the usual system did not come up: starting from snapshot {}",
                flag.snapshot
            ),
            replace::Reason::Chosen => format!("starting from snapshot {}", flag.snapshot),
        }),
        Ok(Outcome::NoGoodSnapshot) => {
            say("no good snapshot this kernel can start: the usual system");
        }
        Err(cause) => say(format!(
            "the usual system, this start is not counted: {cause}"
        )),
    }
    arm(host, paths);
    ExitCode::SUCCESS
}

fn bless(host: &mut RealHost, paths: &SystemPaths) -> ExitCode {
    let from_snapshot = host.exists(&paths.snapboot_flag()).unwrap_or(false);
    if from_snapshot {
        say("the system runs from a snapshot: nothing is confirmed");
        return ExitCode::SUCCESS;
    }
    let confirmed = bless::confirm(host, paths);
    match &confirmed {
        Ok(true) => say("the start is confirmed"),
        Ok(false) => say("the counter is full already"),
        Err(cause) => say(format!("the counter was not put back: {cause}")),
    }
    let kept = keep(host, paths);
    if confirmed.is_ok() && kept {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Keeps the system as the last good one, when it is; `false` only when that
/// was tried and failed.
fn keep(host: &mut RealHost, paths: &SystemPaths) -> bool {
    let snapshots = Btrfs::new(RealHost, paths);
    let faults = bless::all_faults(host, paths, &snapshots);
    if !faults.is_empty() {
        say(format!("not kept as good: {}", faults.join(", ")));
        return true;
    }
    match bless::mark_good(&snapshots) {
        Ok(made) => say(format!("the last good snapshot is {made}")),
        Err(error) => {
            say(format!("no good snapshot was made: {}", error.message()));
            return false;
        }
    }
    match last_image::renew(host, paths, Kernel::Running) {
        Ok(Renewed::Yes) => say("the last good image has the kernel of this start"),
        Ok(Renewed::NotNeeded) => say("the last good image has this kernel already"),
        Ok(Renewed::KernelReplaced) => {
            say("the kernel was replaced since the start: the last good image stays");
            return true;
        }
        Err(cause) => {
            say(format!("the last good image was not renewed: {cause}"));
            return false;
        }
    }
    match bless::let_go_of_older(&snapshots) {
        Ok(_) => true,
        Err(error) => {
            say(format!(
                "older good snapshots were not removed: {}",
                error.message()
            ));
            false
        }
    }
}

/// Exit code 1 makes systemd leave the unit out instead of failing it.
fn may_hibernate(host: &mut RealHost, paths: &SystemPaths) -> ExitCode {
    match host.exists(&paths.snapboot_flag()) {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => {
            say(
                "hibernation refused: the system runs from a snapshot, and its memory would come \
                 back over another root; `rachi snap confirm` or `rachi snap cancel` first",
            );
            ExitCode::FAILURE
        }
        Err(cause) => {
            say(format!(
                "hibernation refused: whether the system runs from a snapshot is unknown: {cause}"
            ));
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let paths = SystemPaths::default();
    let mut host = RealHost;
    match cli.command {
        Command::Initrd => initrd(&mut host, &paths),
        Command::Bless => bless(&mut host, &paths),
        Command::MayHibernate => may_hibernate(&mut host, &paths),
        Command::FirstImage => match last_image::renew(&mut host, &paths, Kernel::Installed) {
            Ok(Renewed::KernelReplaced) => {
                say("the kernel, its modules and the initramfs on the disk do not belong together");
                ExitCode::FAILURE
            }
            Ok(_) => ExitCode::SUCCESS,
            Err(cause) => {
                say(format!("the last good image was not made: {cause}"));
                ExitCode::FAILURE
            }
        },
        Command::Disarm => match watchdog::stop(&paths) {
            Ok(()) => ExitCode::SUCCESS,
            Err(cause) => {
                say(format!("the watchdog was not stopped: {cause}"));
                ExitCode::FAILURE
            }
        },
    }
}
