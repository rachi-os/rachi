//! The modules of the bar by lane: `module list|add|remove|move`.
//!
//! A lane change is one edit appended to the user's layer (`Config::push_bar_edit`); `--index`
//! becomes the module before that place in the lane as the bar shows it now (`Lanes::anchor`), so
//! the edit survives a changed base. Without `--index` a module goes to the end of the lane.
//!
//! No command promises a place the shell does not give (M9 T85). The shell orders a module within its
//! island (D-007) and leaves it out when it is removed; it does not carry a module to another island or
//! lane, and it has no module but its own until plugins bring theirs (M9 T86). So an edit whose lanes the
//! shell could not draw (`Lanes::misplaced`) is refused and nothing is written.

use rachi_agent::{AgentError, Report};
use rachi_config::{Config, Edit, Lanes, Misplaced};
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

fn id_of(edit: &Edit) -> &str {
    match edit {
        Edit::Add { id, .. } | Edit::Remove { id } | Edit::Move { id, .. } => id,
    }
}

/// The refusal of lanes the shell could not draw, said about the module the command names.
fn misplaced(found: &Misplaced, id: &str) -> AgentError {
    let Some(home) = Lanes::home_of(id) else {
        return refuse(
            format!(
                "`{id}` is not a module of the bar; `rachi bar module list` names them (modules of plugins are not built yet)"
            ),
            id,
        );
    };
    let (lane, island) = (home.lane.name(), home.island);
    let message = match found {
        Misplaced::Lane(_) => format!(
            "`{id}` belongs to the island `{island}` of the lane `{lane}` and is not carried to another lane"
        ),
        Misplaced::Island(_) | Misplaced::Unknown(_) => format!(
            "`{id}` stays in the island `{island}`: that place of `{lane}` is among the modules of another island"
        ),
    };
    refuse(message, id)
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
            if Lanes::home_of(id).is_none() {
                return Err(misplaced(&Misplaced::Unknown(id.clone()), id));
            }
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
    let next = resolved(&bar.with_edit(monitor, &edit), monitor).lanes;
    if let Some(found) = next
        .misplaced()
        .filter(|_| !matches!(edit, Edit::Remove { .. }))
    {
        return Err(misplaced(&found, id_of(&edit)));
    }
    let applied = config.push_bar_edit(monitor, &edit, dry_run)?;
    report(
        Outcome::wrote(applied, monitor.map(str::to_owned)),
        resolved(&bar.with_edit(monitor, &edit), monitor),
    )
}
