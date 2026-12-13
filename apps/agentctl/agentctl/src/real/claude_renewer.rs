//! Renews a stored login by running `claude auth status` in a throwaway config folder.

use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use agentctl_providers::claude_code::renew::Renewer;

use super::search_path::find_program;

/// A hung `claude` must not hold the daemon's lock forever.
const TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(100);

/// The real `Renewer`. `claude` is `AGENTCTL_CLAUDE` or found on the daemon's `PATH`.
pub struct ClaudeRenewer {
    claude: String,
    path: String,
    timeout: Duration,
}

impl ClaudeRenewer {
    pub fn new(claude: &str, path: &str) -> Self {
        Self {
            claude: claude.to_string(),
            path: path.to_string(),
            timeout: TIMEOUT,
        }
    }

    #[cfg(test)]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

impl Renewer for ClaudeRenewer {
    /// Empty when the command ran, even if it exited with a failure: what the renewal did
    /// is read from the files it left. Text only when it could not run or hung.
    fn run(&self, config_dir: &Path) -> String {
        let Some(program) = find_program(&self.claude, &self.path) else {
            return format!("{}: not found on PATH", self.claude);
        };
        let mut child = match Command::new(program)
            .args(["auth", "status", "--json"])
            .env("CLAUDE_CONFIG_DIR", config_dir)
            .env("PATH", &self.path)
            .current_dir(config_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(cause) => return cause.to_string(),
        };
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return String::new(),
                Ok(None) if started.elapsed() >= self.timeout => {
                    drop(child.kill());
                    drop(child.wait());
                    return format!("timed out after {} s", self.timeout.as_secs());
                }
                Ok(None) => thread::sleep(POLL),
                Err(cause) => return cause.to_string(),
            }
        }
    }
}
