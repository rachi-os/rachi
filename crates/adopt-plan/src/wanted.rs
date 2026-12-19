//! What adopt wants to put on a machine, apart from what the machine is.

use install_model::{SESSION_USER_UNITS, SHELL_MODULE};
use rachi_paths::SystemPaths;
use schemars::JsonSchema;
use serde::Serialize;

/// The packages the session needs beside the existing desktop, one name per
/// line with `#` comments. The list lives in the distribution's tree so the
/// fixtures of the VM tests put the same packages into their offline repository.
const SESSION_PACKAGES: &str = include_str!("../../../distributions/arch/adopt/packages.txt");

/// The names of a package list: blank lines and comments dropped.
pub(crate) fn package_names(list: &str) -> Vec<String> {
    list.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// What a user may have set up themselves that the session would replace,
/// relative to the home directory.
const USER_CONFIGS: &[&str] = &[".config/niri", ".config/quickshell"];

/// The service of the `rachi` package that has to run from the first login.
const SERVICES: &[&str] = &["rachi-pkg-helper.service"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AdoptWanted {
    pub packages: Vec<String>,
    /// Files of the system that the plan lays and that may already be there.
    pub system_files: Vec<String>,
    pub user_configs: Vec<String>,
    pub services: Vec<String>,
    /// Modules to enable (`rachi module enable`), like the installer does.
    pub modules: Vec<String>,
    /// User units enabled for every user, the same list the installer enables.
    pub user_units: Vec<String>,
    /// Whether this build can apply the bootloader takeover. When it cannot,
    /// the plan keeps their loader whatever the boot partition allows, and
    /// says so.
    pub bootloader_takeover: bool,
}

impl AdoptWanted {
    /// The wish for an Arch system: the session set of the installer's medium.
    pub fn arch(paths: &SystemPaths) -> Self {
        let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Self {
            packages: package_names(SESSION_PACKAGES),
            system_files: [paths.package_guard_hook(), paths.modules_config()]
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            user_configs: owned(USER_CONFIGS),
            services: owned(SERVICES),
            modules: owned(&[SHELL_MODULE]),
            user_units: owned(SESSION_USER_UNITS),
            bootloader_takeover: true,
        }
    }
}
