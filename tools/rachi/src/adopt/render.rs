//! The plan as text for a person: what is added, what is replaced, the steps
//! in order, and the table of guarantees with what holds and why.

use adopt_plan::{AdoptPlan, AdoptStep, Guarantee, SnapshotKind};

/// A list as one line, or `none`.
fn listed(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_owned()
    } else {
        items.join(", ")
    }
}

fn snapshot_line(kind: SnapshotKind) -> &'static str {
    match kind {
        SnapshotKind::SnapperRoot => "snapper, with the configuration of the root that is there",
        SnapshotKind::OurBtrfs => "a btrfs snapshot of our own",
        SnapshotKind::None => "none: undo works from the record only",
    }
}

fn step_line(step: &AdoptStep) -> String {
    match step {
        AdoptStep::TakeSnapshot { kind } => {
            format!("take a snapshot of the root and /home ({kind:?})")
        }
        AdoptStep::WriteRecord => "write the record: packages before, files to replace".to_owned(),
        AdoptStep::MoveUserConfigs { paths } => {
            format!("set aside the user configuration: {}", listed(paths))
        }
        AdoptStep::InstallPackages { packages } => {
            format!("install {} package(s)", packages.len())
        }
        AdoptStep::AddSession => "add our session beside the existing ones".to_owned(),
        AdoptStep::LayDefaults { files } => format!("lay {} file(s)", files.len()),
        AdoptStep::EnableServices { units } => format!("enable {}", listed(units)),
        AdoptStep::WriteInstallToml => "write install.toml with mode = adopted".to_owned(),
    }
}

fn guarantee_line(guarantee: &Guarantee) -> String {
    let verdict = if guarantee.holds {
        "holds"
    } else {
        "does not hold"
    };
    format!("  {}: {verdict}; {}", guarantee.what, guarantee.why)
}

/// What `--dry-run` prints without `--json`. A refusal has no plan to show
/// (it is an error of the command), so it prints nothing.
pub fn plan(plan: &AdoptPlan) -> String {
    let AdoptPlan::Plan {
        packages_to_add,
        files_to_replace,
        user_configs_to_move,
        snapshot,
        guarantees,
        steps,
    } = plan
    else {
        return String::new();
    };
    let mut lines = vec![
        "rachi adopt would change this machine as follows (nothing is changed now):".to_owned(),
        format!("packages to install: {}", listed(packages_to_add)),
        format!("files to replace: {}", listed(files_to_replace)),
        format!(
            "user configuration to set aside: {}",
            listed(user_configs_to_move)
        ),
        format!("snapshot: {}", snapshot_line(*snapshot)),
        "steps:".to_owned(),
    ];
    lines.extend(
        steps
            .iter()
            .enumerate()
            .map(|(index, step)| format!("  {}. {}", index + 1, step_line(step))),
    );
    lines.push("guarantees:".to_owned());
    lines.extend(guarantees.iter().map(guarantee_line));
    lines.join("\n")
}
