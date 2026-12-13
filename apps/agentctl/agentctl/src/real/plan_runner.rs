//! Runs the steps of a plan with processes of the system, one after another, no shell.

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use agentctl_core::daemon::errors::STEP_FAILED;
use agentctl_core::provider::unsupported;
use agentctl_providers::claude_code::service::PlanRunner;
use agentctl_providers::claude_code::sessions::Step;
use rachi_agent::AgentError;
use rustix::process::{Pid, Signal, kill_process};

use super::search_path::find_program;

/// How long `WaitExit` waits for a conversation to end before the plan gives up.
const EXIT_PATIENCE: Duration = Duration::from_secs(30);
const EXIT_POLL: Duration = Duration::from_millis(100);

/// The real `PlanRunner`. Programs are looked up on the `PATH` it was made with (the
/// environment of the daemon), not on the process's.
pub struct ProcessRunner {
    path: String,
    patience: Duration,
}

impl ProcessRunner {
    pub fn new(path: &str) -> Self {
        Self {
            path: path.to_string(),
            patience: EXIT_PATIENCE,
        }
    }

    /// How long `WaitExit` waits (tests shorten it).
    #[cfg(test)]
    pub fn with_patience(mut self, patience: Duration) -> Self {
        self.patience = patience;
        self
    }

    fn command(&self, argv: &[String], cwd: &str) -> Result<Command, AgentError> {
        let (program, arguments) = argv
            .split_first()
            .ok_or_else(|| failed("the step has an empty command line"))?;
        let found = find_program(program, &self.path)
            .ok_or_else(|| failed(format!("{program}: not found on PATH")))?;
        let mut command = Command::new(found);
        command.args(arguments).env("PATH", &self.path);
        if !cwd.is_empty() {
            command.current_dir(cwd);
        }
        Ok(command)
    }

    fn run_to_the_end(&self, argv: &[String], cwd: &str) -> Result<(), AgentError> {
        let status = self
            .command(argv, cwd)?
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|cause| failed(format!("{}: {cause}", argv[0])))?;
        if status.success() {
            return Ok(());
        }
        Err(failed(format!("{} ended with {status}", argv[0])))
    }

    /// Starts the command in a group of its own so it outlives a daemon restart; a thread
    /// reaps it, so it never stays a zombie.
    fn spawn_detached(&self, argv: &[String], cwd: &str) -> Result<(), AgentError> {
        let mut child = self
            .command(argv, cwd)?
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|cause| failed(format!("{}: {cause}", argv[0])))?;
        thread::spawn(move || drop(child.wait()));
        Ok(())
    }

    fn wait_for_exit(&self, pid: u32) -> Result<(), AgentError> {
        let proc_entry = PathBuf::from(format!("/proc/{pid}"));
        let started = Instant::now();
        while proc_entry.exists() {
            if started.elapsed() >= self.patience {
                return Err(failed(format!("pid {pid} did not exit in time")));
            }
            thread::sleep(EXIT_POLL);
        }
        Ok(())
    }
}

fn terminate(pid: u32) -> Result<(), AgentError> {
    let target = i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .ok_or_else(|| failed(format!("{pid} is not a process id")))?;
    kill_process(target, Signal::TERM).map_err(|cause| failed(format!("SIGTERM {pid}: {cause}")))
}

fn failed(message: impl Into<String>) -> AgentError {
    AgentError::new(STEP_FAILED, message)
}

impl PlanRunner for ProcessRunner {
    fn run(&self, steps: &[Step]) -> Result<(), AgentError> {
        for step in steps {
            match step {
                Step::Run { argv, cwd } => self.run_to_the_end(argv, cwd)?,
                Step::Spawn { argv, cwd } => self.spawn_detached(argv, cwd)?,
                Step::WaitExit { pid } => self.wait_for_exit(*pid)?,
                Step::Terminate { pid } => terminate(*pid)?,
                Step::FocusWindow { .. } => return Err(unsupported("claude-code", "wm.focus")),
            }
        }
        Ok(())
    }
}
