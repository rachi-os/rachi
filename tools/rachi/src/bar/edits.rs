//! The modules of the bar by lane: `module list|add|remove|move`.
//!
//! A lane change is one edit appended to the user's layer (`Config::push_bar_edit`); `--index`
//! becomes the module before that place in the lane as the bar shows it now (`Lanes::anchor`), so
//! the edit survives a changed base. Without `--index` a module goes to the end of the lane.

use rachi_agent::{AgentError, Report};
use rachi_config::{Config, Edit, Lanes};
use serde_json::Value;

use super::report::{Outcome, report, resolved};
use super::{Lane, ModuleCommand};

const END: usize = usize::MAX;

const fn lane_of(lane: Lane) -> rachi_config::Lane {
    match lane {
        Lane::Start => rachi_config::Lane::Start,
        Lane::Center => rachi_config::Lane::Center,
        Lane::End => rachi_config::Lane::End,
    }
}

fn refuse(message: String, id: &str) -> AgentError {
    AgentError::invalid_input(message).detail("argument", id)
}

fn place(index: Option<u32>) -> usize {
    index.map_or(END, |at| usize::try_from(at).unwrap_or(END))
}

/// The edit a command stands for, judged by the bar as it is now.
fn edit_of(command: &ModuleCommand, lanes: &Lanes) -> Result<Option<Edit>, AgentError> {
    Ok(match command {
        ModuleCommand::List { .. } => None,
        ModuleCommand::Add {
            id, lane, index, ..
        } => {
            if lanes.contains(id) {
                return Err(refuse(
                    format!("`{id}` is on the bar already; `rachi bar module move` places it"),
                    id,
                ));
            }
            let lane = lane_of(*lane);
            Some(Edit::Add {
                id: id.clone(),
                lane,
                after: lanes.anchor(lane, place(*index), None),
            })
        }
        ModuleCommand::Remove { id, .. } => {
            if !lanes.contains(id) {
                return Err(refuse(format!("`{id}` is not on the bar"), id));
            }
            Some(Edit::Remove { id: id.clone() })
        }
        ModuleCommand::Move {
            id, lane, index, ..
        } => {
            if !lanes.contains(id) {
                return Err(refuse(format!("`{id}` is not on the bar"), id));
            }
            let lane = lane_of(*lane);
            Some(Edit::Move {
                id: id.clone(),
                lane,
                after: lanes.anchor(lane, place(*index), Some(id)),
            })
        }
    })
}

fn flags(command: &ModuleCommand) -> (Option<&str>, bool) {
    match command {
        ModuleCommand::List { monitor } => (monitor.monitor.as_deref(), false),
        ModuleCommand::Add {
            monitor, dry_run, ..
        }
        | ModuleCommand::Remove {
            monitor, dry_run, ..
        }
        | ModuleCommand::Move {
            monitor, dry_run, ..
        } => (monitor.monitor.as_deref(), dry_run.dry_run),
    }
}

pub fn run(command: &ModuleCommand, config: &Config) -> Result<Report<Value>, AgentError> {
    let (monitor, dry_run) = flags(command);
    let bar = config.bar()?;
    let lanes = resolved(&bar, monitor).lanes;
    let Some(edit) = edit_of(command, &lanes)? else {
        return report(
            Outcome::read(None, monitor.map(str::to_owned)),
            resolved(&bar, monitor),
        );
    };
    let applied = config.push_bar_edit(monitor, &edit, dry_run)?;
    report(
        Outcome::wrote(applied, monitor.map(str::to_owned)),
        resolved(&bar.with_edit(monitor, &edit), monitor),
    )
}
