//! `rachi adopt`: turns an Arch system someone else installed into RachiOS
//! in place. `--dry-run` reads the machine, prints what would be done and
//! changes nothing; without it the plan is applied (`apply`). `--undo`
//! takes the latest run back (`undo`).

mod apply;
pub mod errors;
mod render;
mod undo;

use std::path::PathBuf;

use adopt_plan::{AdoptPlan, AdoptWanted, Refusal, RefusalId};
use clap::Args;
use rachi_agent::{AgentError, ErrorSpec, Report, ids, output_schema};
use rachi_host::HostError;
use serde_json::{Value, json};

use crate::Environment;

#[derive(Args)]
pub struct Arguments {
    /// Show what would be done and change nothing
    #[arg(long, conflicts_with = "undo")]
    pub dry_run: bool,
    /// Take back the last adopt
    #[arg(long)]
    pub undo: bool,
    /// With --undo: go back to the snapshot taken before the run (needs a restart)
    #[arg(long, requires = "undo")]
    pub from_snapshot: bool,
    /// Install the packages from this local repository too (offline use and tests)
    #[arg(long, value_name = "DIR", conflicts_with_all = ["dry_run", "undo"])]
    pub repository: Option<PathBuf>,
}

/// The error of a refusal of the plan: the id the plan gave it, with the
/// exit code the catalogue of this command declares.
fn refusal_spec(id: RefusalId) -> ErrorSpec {
    match id {
        RefusalId::Nixos => errors::NIXOS,
        RefusalId::CachyosWaits => errors::CACHYOS_WAITS,
        RefusalId::UnsupportedDistribution => errors::UNSUPPORTED_DISTRIBUTION,
        RefusalId::AlreadyRachios => errors::ALREADY_RACHIOS,
    }
}

/// A refusal of the plan as the error of the command.
fn refusal_error(refusal: Refusal) -> AgentError {
    AgentError::new(refusal_spec(refusal.id), refusal.reason.clone())
        .detail("reason", refusal.reason)
}

fn from_host(error: HostError) -> AgentError {
    if error.is_denied() {
        AgentError::new(ids::AUTH_REQUIRED, error.to_string())
            .detail("action", "read the system to adopt it")
    } else {
        AgentError::internal(error)
    }
}

/// Reads the machine and plans; nothing is written. The host is the one of
/// `Environment::host`, so a temporary root never asks the real machine.
fn dry_run(environment: &Environment) -> Result<Report<AdoptPlan>, AgentError> {
    let mut host = environment.host()?;
    let wanted = AdoptWanted::arch(&environment.system);
    let facts = adopt_plan::probe(&mut *host, &environment.system, &wanted).map_err(from_host)?;
    match adopt_plan::plan(&facts, &wanted) {
        AdoptPlan::Refused(refusal) => Err(refusal_error(refusal)),
        plan => {
            let text = render::plan(&plan);
            Ok(Report::ok(plan, text))
        }
    }
}

/// Changing the system needs root before anything else is looked at, so
/// that the answer to a caller without rights does not depend on the machine.
fn require_root(environment: &Environment, action: &str) -> Result<(), AgentError> {
    if environment.reader().effective_uid() == 0 {
        return Ok(());
    }
    Err(
        AgentError::new(ids::AUTH_REQUIRED, "adopting the system needs root")
            .detail("action", action),
    )
}

pub fn run(arguments: &Arguments, environment: &Environment) -> Result<Report<Value>, AgentError> {
    if arguments.dry_run {
        return dry_run(environment).and_then(into_value);
    }
    if arguments.undo {
        require_root(environment, "undo")?;
        return undo::run(environment, arguments.from_snapshot).and_then(into_value);
    }
    require_root(environment, "apply")?;
    apply::run(environment, arguments.repository.clone()).and_then(into_value)
}

/// The data of any report as JSON, so that the two outcomes share one type.
fn into_value<Data: serde::Serialize>(report: Report<Data>) -> Result<Report<Value>, AgentError> {
    let data = serde_json::to_value(report.data).map_err(AgentError::internal)?;
    Ok(Report {
        data,
        text: report.text,
        code: report.code,
    })
}

/// The schema of what `--dry-run --json` and a run print and the ids the command
/// raises, with the fields of their `details`.
pub fn schema() -> Result<Value, AgentError> {
    let ids: Vec<Value> = errors::ALL
        .iter()
        .map(|spec| {
            let details: Vec<Value> = spec
                .details
                .iter()
                .map(|field| {
                    json!({
                        "name": field.name,
                        "required": field.required,
                        "description": field.description,
                    })
                })
                .collect();
            json!({
                "id": spec.id,
                "code": spec.code.as_u8(),
                "summary": spec.summary,
                "details": details,
            })
        })
        .collect();
    Ok(json!({
        "commands": {
            "adopt": output_schema::<AdoptPlan>(),
            "adopt_apply": output_schema::<apply::Applied>(),
            "adopt_undo": output_schema::<undo::Undone>(),
        },
        "errors": ids,
    }))
}
