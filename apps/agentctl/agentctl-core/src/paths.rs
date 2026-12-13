//! Where agentctl keeps its files (10.2). A pure function of an environment
//! map and the home directory, so tests never touch the real one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rachi_agent::{AgentError, ErrorSpec, ExitCode};

const APP: &str = "agentctl";

/// Error ids of path resolution.
pub mod errors {
    use super::{ErrorSpec, ExitCode};

    pub const NO_RUNTIME_DIR: ErrorSpec = ErrorSpec {
        id: "paths.no_runtime_dir",
        code: ExitCode::Failure,
        summary: "There is no runtime directory: XDG_RUNTIME_DIR is not set",
        details: &[],
    };

    pub const ALL: &[ErrorSpec] = &[NO_RUNTIME_DIR];
}

/// The three directories of agentctl.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    /// The store: `check.enc`, `accounts/`, `meta.json`, `state.json`.
    pub data_dir: PathBuf,
    /// `policy.toml` and the settings.
    pub config_dir: PathBuf,
    /// The socket and `status.json`.
    pub runtime_dir: PathBuf,
}

impl Paths {
    /// `AGENTCTL_HOME` puts everything under one folder (`data`, `config`,
    /// `run`). Otherwise `XDG_DATA_HOME` or `<home>/.local/share`,
    /// `XDG_CONFIG_HOME` or `<home>/.config`, and `XDG_RUNTIME_DIR`, each
    /// with `agentctl` below. `AGENTCTL_RUNTIME_DIR` overrides the runtime
    /// directory in both modes. A missing `XDG_RUNTIME_DIR` is an error: the
    /// runtime directory belongs to the login session and has no fallback.
    pub fn from_env(env: &HashMap<String, String>, home: &Path) -> Result<Paths, AgentError> {
        let value = |name: &str| env.get(name).filter(|text| !text.is_empty());
        let runtime_override = value("AGENTCTL_RUNTIME_DIR").map(PathBuf::from);
        if let Some(base) = value("AGENTCTL_HOME").map(PathBuf::from) {
            return Ok(Paths {
                data_dir: base.join("data"),
                config_dir: base.join("config"),
                runtime_dir: runtime_override.unwrap_or_else(|| base.join("run")),
            });
        }
        let data_home = value("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        let config_home = value("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let runtime_dir = match runtime_override {
            Some(directory) => directory,
            None => {
                let runtime = value("XDG_RUNTIME_DIR").ok_or_else(|| {
                    AgentError::new(
                        errors::NO_RUNTIME_DIR,
                        "XDG_RUNTIME_DIR is not set; log in through a session or set AGENTCTL_RUNTIME_DIR",
                    )
                })?;
                Path::new(runtime).join(APP)
            }
        };
        Ok(Paths {
            data_dir: data_home.join(APP),
            config_dir: config_home.join(APP),
            runtime_dir,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn xdg_variables_are_used() {
        let paths = Paths::from_env(
            &env(&[
                ("XDG_DATA_HOME", "/d"),
                ("XDG_CONFIG_HOME", "/c"),
                ("XDG_RUNTIME_DIR", "/r"),
            ]),
            Path::new("/home/user"),
        )
        .unwrap();
        assert_eq!(paths.data_dir, Path::new("/d/agentctl"));
        assert_eq!(paths.config_dir, Path::new("/c/agentctl"));
        assert_eq!(paths.runtime_dir, Path::new("/r/agentctl"));
    }

    #[test]
    fn home_is_the_fallback_for_data_and_config() {
        let paths =
            Paths::from_env(&env(&[("XDG_RUNTIME_DIR", "/r")]), Path::new("/home/user")).unwrap();
        assert_eq!(
            paths.data_dir,
            Path::new("/home/user/.local/share/agentctl")
        );
        assert_eq!(paths.config_dir, Path::new("/home/user/.config/agentctl"));
    }

    #[test]
    fn agentctl_home_wins_over_xdg() {
        let paths = Paths::from_env(
            &env(&[("AGENTCTL_HOME", "/t"), ("XDG_DATA_HOME", "/d")]),
            Path::new("/home/user"),
        )
        .unwrap();
        assert_eq!(paths.data_dir, Path::new("/t/data"));
        assert_eq!(paths.config_dir, Path::new("/t/config"));
        assert_eq!(paths.runtime_dir, Path::new("/t/run"));
    }

    #[test]
    fn runtime_override_applies_in_both_modes() {
        let overridden = env(&[("AGENTCTL_RUNTIME_DIR", "/x")]);
        let xdg = Paths::from_env(&overridden, Path::new("/h")).unwrap();
        assert_eq!(xdg.runtime_dir, Path::new("/x"));
        let mut with_home = overridden;
        with_home.insert("AGENTCTL_HOME".to_owned(), "/t".to_owned());
        let home = Paths::from_env(&with_home, Path::new("/h")).unwrap();
        assert_eq!(home.runtime_dir, Path::new("/x"));
    }

    #[test]
    fn a_missing_runtime_dir_is_an_error() {
        let error = Paths::from_env(&env(&[]), Path::new("/h")).unwrap_err();
        assert_eq!(error.id(), "paths.no_runtime_dir");
    }
}
