//! The apply: the protection first, then every step that changes the system,
//! each one journaled before it runs.

use std::path::Path;

use adopt_plan::{AdoptPlan, AdoptStep};
use rachi_host::Host;
use rachi_paths::SystemPaths;
use rachi_snap::{SnapshotFs, Timestamp};

use crate::error::{ApplyError, Result};
use crate::journal::StepState;
use crate::logged::run_logged;
use crate::names::step_name;
use crate::protect::protect_steps;
use crate::record::Record;
use crate::step_packages::ApplyOptions;
use crate::step_run::StepRun;
use crate::{
    step_defaults, step_install_toml, step_modules, step_packages, step_services, step_session,
    step_user_units, takeover,
};

const FINAL_STEP: &str = "write_install_toml";
const UNDO_STEP: &str = "undo";

/// Protects the machine ([`protect`](crate::protect)), then runs the other
/// steps of `plan` in its order. The record comes back when the last step is
/// done.
///
/// A step that fails gets a `failed` line, later steps do not run, and the
/// error is [`ApplyError::Step`]; the record stays for `--undo`.
///
/// A second run on a machine whose latest record was not finished (a cut,
/// a failure, no `undo` after it) is refused with
/// [`ApplyError::Interrupted`]: resuming would need every step to be
/// repeatable, and the simple safe choice is to go back first.
pub fn apply(
    host: &mut dyn Host,
    snapshots: &dyn SnapshotFs,
    paths: &SystemPaths,
    plan: &AdoptPlan,
    clock: fn() -> Timestamp,
    options: &ApplyOptions,
) -> Result<Record> {
    refuse_over_unsettled_record(host, paths)?;
    let (record, taken) = protect_steps(host, snapshots, paths, plan, clock)?;
    let AdoptPlan::Plan {
        files_to_replace,
        steps,
        ..
    } = plan
    else {
        return Err(ApplyError::NothingToProtect);
    };
    for (index, step) in steps.iter().enumerate().skip(taken) {
        let name = step_name(step);
        let run = StepRun {
            record: &record,
            paths,
            index,
            name,
            clock,
        };
        run_logged(host, &record, (index, name), clock, |host| match step {
            AdoptStep::InstallPackages { packages } => {
                step_packages::run(host, &run, packages, files_to_replace, options)
            }
            AdoptStep::AddSession => step_session::run(host, &run),
            AdoptStep::LayDefaults { files } => step_defaults::run(host, &run, files),
            AdoptStep::EnableServices { units } => step_services::run(host, &run, units),
            AdoptStep::EnableModules { modules } => step_modules::run(host, &run, modules),
            AdoptStep::EnableUserUnits { units } => step_user_units::run(host, &run, units),
            AdoptStep::WriteInstallToml => step_install_toml::run(host, &run),
            AdoptStep::KeepTheirLoaderEntry { loader } => {
                takeover::keep_their_loader_entry(host, &run, *loader)
            }
            AdoptStep::InstallLimine { esp_mount } => {
                takeover::install_limine(host, &run, Path::new(esp_mount))
            }
            AdoptStep::BuildUki => takeover::build_uki(host, &run, &takeover::esp_root(steps)?),
            AdoptStep::EnableBootCounter => {
                takeover::enable_boot_counter(host, &run, &takeover::esp_root(steps)?)
            }
            AdoptStep::WriteLastGoodEntry => {
                takeover::write_last_good_entry(host, &run, &takeover::esp_root(steps)?)
            }
            AdoptStep::PutOursFirst => takeover::put_ours_first(host, &run),
            _ => unreachable!("protection steps were taken before"),
        })?;
    }
    Ok(record)
}

/// A record is settled when its install record was written (the run is
/// whole) or an `undo` step finished on it. Any other latest record is a run
/// the machine still carries half of.
fn refuse_over_unsettled_record(host: &mut dyn Host, paths: &SystemPaths) -> Result<()> {
    let Some(latest) = Record::latest(host, paths)? else {
        return Ok(());
    };
    let entries = latest.journal(host)?;
    let finished = |name: &str| {
        entries
            .iter()
            .any(|entry| entry.step == name && entry.state == StepState::Done)
    };
    if finished(FINAL_STEP) || finished(UNDO_STEP) {
        return Ok(());
    }
    if entries.is_empty() {
        // Cut off before the first line: nothing was changed.
        return Ok(());
    }
    Err(ApplyError::Interrupted {
        record: latest.dir().to_string_lossy().into_owned(),
    })
}
