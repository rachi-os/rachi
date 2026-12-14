//! Starting a program detached from the one that asked.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use std::os::unix::process::CommandExt;

use rachi_agent::AgentError;

/// A program to start: its argument list (the first is the program) and where it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub argv: Vec<String>,
    pub working_dir: Option<PathBuf>,
}

pub trait Launcher {
    /// Starts the program and answers its process id; does not wait for it.
    fn start(&self, launch: &Launch) -> Result<u32, AgentError>;
}

/// Starts programs for real: no shell, its own process group (a signal to the terminal or to
/// `rachi` does not reach it), standard streams on `/dev/null`.
pub struct SystemLauncher;

impl Launcher for SystemLauncher {
    fn start(&self, launch: &Launch) -> Result<u32, AgentError> {
        let (program, arguments) = launch
            .argv
            .split_first()
            .ok_or_else(|| AgentError::internal("nothing to start: the argument list is empty"))?;
        let mut command = Command::new(program);
        command
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        if let Some(directory) = launch.working_dir.as_ref().filter(|path| path.is_dir()) {
            command.current_dir(directory);
        }
        command
            .spawn()
            .map(|child| child.id())
            .map_err(|cause| AgentError::internal(format!("cannot start {program}: {cause}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_does_not_exist_is_an_error_not_a_process() {
        let launch = Launch {
            argv: vec!["rachi-no-such-program-for-test".to_owned()],
            working_dir: None,
        };
        assert!(SystemLauncher.start(&launch).is_err());
    }

    #[test]
    fn an_empty_argument_list_is_refused() {
        let launch = Launch {
            argv: vec![],
            working_dir: None,
        };
        assert!(SystemLauncher.start(&launch).is_err());
    }
}
