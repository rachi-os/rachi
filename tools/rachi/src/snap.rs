//! `rachi snap`: the snapshots of the system, and the way out of one it was
//! started from.

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, DryRunFlag, Report, ids, output_schema};
use rachi_host::Host;
use rachi_snap::btrfs::good::GOOD_MARK;
use rachi_snap::started::errors::NOT_IN_A_SNAPSHOT;
use rachi_snap::{ConfigId, Settled, Snapshot, SnapshotId};
use rachi_snapboot_core::bless::{PIN_MARK, YES, marked};
use rachi_snapboot_core::counting;
use rachi_snapboot_core::replace::{Flag, started_from};
use rachi_tx::errors::SYSTEM_SNAPSHOT_BOOT;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Environment;

#[derive(Args)]
pub struct Chosen {
    /// The snapshot, as `rachi snap list` names it: root/12
    id: String,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

#[derive(Subcommand)]
pub enum Command {
    /// List the snapshots, oldest first
    List,
    /// Keep a snapshot until it is unpinned
    Pin(Chosen),
    /// Let a pinned snapshot go with the others of its age
    Unpin(Chosen),
    /// Leave the snapshot the system was started from: the next start is the usual system
    Cancel {
        /// Restart at once
        #[arg(long)]
        reboot: bool,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Make the snapshot the system was started from the usual system; the replaced one is kept
    Confirm {
        /// Restart at once
        #[arg(long)]
        reboot: bool,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
}

#[derive(Serialize, JsonSchema)]
struct Entry {
    #[serde(flatten)]
    snapshot: Snapshot,
    /// Kept until it is unpinned.
    pinned: bool,
    /// Taken of a system that had started and was found sound.
    good: bool,
}

/// What `rachi snap list` prints.
#[derive(Serialize, JsonSchema)]
struct Listing {
    /// The snapshot the running system was started from; `null` in the usual system.
    started_from: Option<Flag>,
    /// By configuration, oldest first.
    snapshots: Vec<Entry>,
}

/// What `rachi snap pin` and `rachi snap unpin` print.
#[derive(Serialize, JsonSchema)]
struct Pinned {
    dry_run: bool,
    id: SnapshotId,
    pinned: bool,
    /// `false` when it was so before.
    changed: bool,
}

/// What `rachi snap cancel` prints.
#[derive(Serialize, JsonSchema)]
struct Cancelled {
    dry_run: bool,
    /// The snapshot that is left; `null` in the usual system.
    started_from: Option<Flag>,
    /// `false` when the next start was one of the usual system already.
    changed: bool,
    /// Whether a restart was asked for.
    rebooting: bool,
}

/// What `rachi snap confirm` prints.
#[derive(Serialize, JsonSchema)]
struct Confirmed {
    dry_run: bool,
    /// The snapshot that becomes the usual system.
    snapshot: SnapshotId,
    /// `false` when it was confirmed before and waits for the restart.
    changed: bool,
    /// Whether a restart was asked for.
    rebooting: bool,
}

fn report<Data: Serialize>(data: &Data, text: String) -> Result<Report<Value>, AgentError> {
    let data = serde_json::to_value(data).map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}

fn need_root(environment: &Environment, action: &str) -> Result<(), AgentError> {
    if environment.host()?.effective_uid() == 0 {
        return Ok(());
    }
    Err(
        AgentError::new(ids::AUTH_REQUIRED, format!("{action} needs root"))
            .detail("action", action),
    )
}

fn list(environment: &Environment) -> Result<Report<Value>, AgentError> {
    let store = environment.snapshots()?;
    let mut snapshots = Vec::new();
    for config in store.configs()? {
        snapshots.extend(store.list(&config)?.into_iter().map(|snapshot| Entry {
            pinned: marked(&snapshot, PIN_MARK),
            good: marked(&snapshot, GOOD_MARK),
            snapshot,
        }));
    }
    let started_from = started_from(&mut *environment.host()?, &environment.system)
        .map_err(AgentError::internal)?;
    let mut lines: Vec<String> = started_from
        .iter()
        .map(|flag| format!("the system runs from snapshot root/{}", flag.snapshot))
        .collect();
    lines.extend(snapshots.iter().map(|entry| {
        let mut line = format!("{}  {}", entry.snapshot.id, entry.snapshot.created);
        for (says, word) in [(entry.good, "good"), (entry.pinned, "pinned")] {
            if says {
                line.push_str("  ");
                line.push_str(word);
            }
        }
        line
    }));
    if snapshots.is_empty() {
        lines.push("no snapshots".to_owned());
    }
    report(
        &Listing {
            started_from,
            snapshots,
        },
        lines.join("\n"),
    )
}

fn pin(
    chosen: &Chosen,
    pinned: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let id: SnapshotId = chosen.id.parse()?;
    need_root(
        environment,
        if pinned {
            "pin a snapshot"
        } else {
            "unpin a snapshot"
        },
    )?;
    // The snapshot service does not work there.
    if environment
        .host()?
        .exists(&environment.system.snapboot_flag())
        .map_err(AgentError::internal)?
    {
        return Err(AgentError::new(
            SYSTEM_SNAPSHOT_BOOT,
            "the system is booted from a snapshot: confirm or leave it first",
        ));
    }
    let store = environment.snapshots()?;
    let found = store
        .list(id.config())?
        .into_iter()
        .find(|snapshot| snapshot.id == id)
        .ok_or_else(|| rachi_snap::unknown_snapshot(&id))?;
    let changed = marked(&found, PIN_MARK) != pinned;
    let dry_run = chosen.dry_run.dry_run;
    if changed && !dry_run {
        store.mark(&id, PIN_MARK, pinned.then_some(YES))?;
    }
    let state = if pinned { "pinned" } else { "unpinned" };
    let text = match (changed, dry_run) {
        (false, _) => format!("{id} is {state} already"),
        (true, true) => format!("{id} would be {state}"),
        (true, false) => format!("{id} is {state}"),
    };
    report(
        &Pinned {
            dry_run,
            id,
            pinned,
            changed,
        },
        text,
    )
}

fn restart(host: &mut dyn Host) -> Result<(), AgentError> {
    let argv = ["systemctl", "reboot"];
    host.run(&argv, None)
        .and_then(|output| output.checked(&argv))
        .map(|_| ())
        .map_err(AgentError::internal)
}

/// The snapshot becomes the root first, the counter is put back after it: a
/// cut between the two starts the snapshot once more, and confirming again
/// goes on from there.
fn confirm(
    reboot: bool,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    need_root(environment, "make a snapshot the usual system")?;
    let mut host = environment.host()?;
    let flag = started_from(&mut *host, &environment.system)
        .map_err(AgentError::internal)?
        .ok_or_else(|| {
            AgentError::new(
                NOT_IN_A_SNAPSHOT,
                "the system was not started from a snapshot",
            )
        })?;
    let snapshot: SnapshotId = format!("{}/{}", ConfigId::root(), flag.snapshot).parse()?;
    let boot =
        counting::boot_partition(&mut *host, &environment.system).map_err(AgentError::internal)?;
    let waits = host
        .exists(&environment.system.reboot_flag())
        .map_err(AgentError::internal)?;
    let rebooting = reboot && !dry_run;
    if !dry_run {
        let _lock = rachi_tx::lock_system(&mut *host, &environment.system)?;
        if !waits {
            let snapshots = environment.snapshots()?;
            // One that was cut after the roots changed places is completed
            // by settling; only the restart is missing then.
            if snapshots.settle()? != Settled::Finished {
                snapshots.rollback(&snapshot)?;
            }
        }
        counting::confirm(&mut *host, &boot).map_err(AgentError::internal)?;
    }
    if rebooting {
        restart(&mut *host)?;
    }
    let text = match (dry_run, waits, rebooting) {
        (true, _, _) => format!("{snapshot} would become the usual system"),
        (_, _, true) => format!("restarting into {snapshot} as the usual system"),
        (_, true, _) => format!("{snapshot} was confirmed already: restart the system"),
        (_, false, _) => format!("{snapshot} is the usual system after a restart"),
    };
    report(
        &Confirmed {
            dry_run,
            snapshot,
            changed: !waits,
            rebooting,
        },
        text,
    )
}

fn cancel(
    reboot: bool,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    need_root(environment, "choose what starts next")?;
    let mut host = environment.host()?;
    let started_from =
        started_from(&mut *host, &environment.system).map_err(AgentError::internal)?;
    let boot =
        counting::boot_partition(&mut *host, &environment.system).map_err(AgentError::internal)?;
    let changed = if dry_run {
        counting::would_confirm(&mut *host, &boot)
    } else {
        counting::confirm(&mut *host, &boot)
    }
    .map_err(AgentError::internal)?;
    let rebooting = reboot && !dry_run;
    if rebooting {
        restart(&mut *host)?;
    }
    let text = match (dry_run, rebooting) {
        (true, _) => "the next start would be one of the usual system",
        (false, true) => "restarting into the usual system",
        (false, false) => "the next start is one of the usual system",
    };
    report(
        &Cancelled {
            dry_run,
            started_from,
            changed,
            rebooting,
        },
        text.to_owned(),
    )
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match command {
        Command::List => list(environment),
        Command::Pin(chosen) => pin(chosen, true, environment),
        Command::Unpin(chosen) => pin(chosen, false, environment),
        Command::Cancel { reboot, dry_run } => cancel(*reboot, dry_run.dry_run, environment),
        Command::Confirm { reboot, dry_run } => confirm(*reboot, dry_run.dry_run, environment),
    }
}

/// The schema of what each command prints.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "list": output_schema::<Listing>(),
            "pin": output_schema::<Pinned>(),
            "unpin": output_schema::<Pinned>(),
            "cancel": output_schema::<Cancelled>(),
            "confirm": output_schema::<Confirmed>(),
        },
    }))
}
