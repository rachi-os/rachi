//! The tag of each step as the journal writes it: the same words the plan
//! prints in its `step` field, so one name finds a step in both.

use adopt_plan::AdoptStep;

/// The journal name of the step that installs the packages.
pub(crate) const INSTALL_PACKAGES: &str = "install_packages";

/// The journal name of `step`.
pub(crate) fn step_name(step: &AdoptStep) -> &'static str {
    match step {
        AdoptStep::TakeSnapshot { .. } => "take_snapshot",
        AdoptStep::WriteRecord => "write_record",
        AdoptStep::MoveUserConfigs { .. } => "move_user_configs",
        AdoptStep::InstallPackages { .. } => INSTALL_PACKAGES,
        AdoptStep::AddSession => "add_session",
        AdoptStep::LayDefaults { .. } => "lay_defaults",
        AdoptStep::EnableServices { .. } => "enable_services",
        AdoptStep::EnableModules { .. } => "enable_modules",
        AdoptStep::EnableUserUnits { .. } => "enable_user_units",
        AdoptStep::WriteInstallToml => "write_install_toml",
        AdoptStep::KeepTheirLoaderEntry { .. } => "keep_their_loader_entry",
        AdoptStep::InstallLimine { .. } => "install_limine",
        AdoptStep::BuildUki => "build_uki",
        AdoptStep::EnableBootCounter => "enable_boot_counter",
        AdoptStep::WriteLastGoodEntry => "write_last_good_entry",
        AdoptStep::PutOursFirst => "put_ours_first",
    }
}

/// The steps that keep the machine as it was and make undo possible; the
/// rest change it.
pub(crate) fn is_protection(step: &AdoptStep) -> bool {
    matches!(
        step,
        AdoptStep::TakeSnapshot { .. } | AdoptStep::WriteRecord | AdoptStep::MoveUserConfigs { .. }
    )
}
