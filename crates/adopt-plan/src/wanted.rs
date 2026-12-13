//! What adopt wants to put on a machine, apart from what the machine is.

use rachi_paths::SystemPaths;
use schemars::JsonSchema;
use serde::Serialize;

/// The packages the session needs beside the existing desktop: the compositor
/// and its helpers, sound, fonts, and the stand-in applications the live
/// medium also carries. Source: `distributions/arch/iso/rachios/packages.x86_64`
/// without the base system, the kernel, the display manager (the one that is
/// there stays) and the installer's tools.
const SESSION_PACKAGES: &[&str] = &[
    "rachi",
    "niri",
    "xwayland-satellite",
    "waybar",
    "fuzzel",
    "mako",
    "swaybg",
    "swaylock",
    "swayidle",
    "alacritty",
    "xdg-desktop-portal-gtk",
    "pipewire",
    "wireplumber",
    "noto-fonts",
    "otf-font-awesome",
];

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
}

impl AdoptWanted {
    /// The wish for an Arch system: the session set of the installer's medium.
    pub fn arch(paths: &SystemPaths) -> Self {
        let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Self {
            packages: owned(SESSION_PACKAGES),
            system_files: [paths.package_guard_hook(), paths.modules_config()]
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            user_configs: owned(USER_CONFIGS),
            services: owned(SERVICES),
        }
    }
}
