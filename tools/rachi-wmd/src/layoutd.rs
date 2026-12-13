//! How the daemon runs `rachi-layoutd`: the program beside it (or
//! `$RACHI_LAYOUTD`), told the same system root and the same test compositor.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use rachi_wm_runtime::choice::DevCompositor;

use crate::supervise::Plan;

pub const PROGRAM: &str = "rachi-layoutd";
pub const PROGRAM_ENV: &str = "RACHI_LAYOUTD";

/// The plan to supervise, or `None` when this program's own path is unknown.
pub fn plan(root: Option<&Path>, dev: Option<DevCompositor>) -> Option<Plan> {
    let program = program(std::env::var_os(PROGRAM_ENV), std::env::current_exe().ok())?;
    Some(Plan::new(program, arguments(root, dev)))
}

fn program(explicit: Option<OsString>, own: Option<PathBuf>) -> Option<PathBuf> {
    match explicit.filter(|value| !value.is_empty()) {
        Some(explicit) => Some(PathBuf::from(explicit)),
        None => own.map(|path| path.with_file_name(PROGRAM)),
    }
}

fn arguments(root: Option<&Path>, dev: Option<DevCompositor>) -> Vec<OsString> {
    let mut args = Vec::new();
    if let Some(root) = root {
        args.extend(["--root".into(), root.into()]);
    }
    let named = dev
        .and_then(|dev| dev.to_possible_value())
        .map(|value| value.get_name().to_owned());
    if let Some(name) = named {
        args.extend(["--dev-compositor".into(), name.into()]);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_the_env_one_else_beside_the_daemon() {
        let own = Some(PathBuf::from("/opt/rachi/rachi-wmd"));
        assert_eq!(
            program(Some("/x/layoutd".into()), own.clone()),
            Some(PathBuf::from("/x/layoutd"))
        );
        assert_eq!(
            program(Some(OsString::new()), own),
            Some(PathBuf::from("/opt/rachi/rachi-layoutd"))
        );
    }

    #[test]
    fn it_gets_the_root_and_the_test_compositor_of_the_daemon() {
        let args = arguments(Some(Path::new("/r")), Some(DevCompositor::Mem));
        assert_eq!(args, ["--root", "/r", "--dev-compositor", "mem"]);
        assert!(arguments(None, None).is_empty());
    }
}
