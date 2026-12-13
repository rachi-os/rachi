//! The plans that continue or open a conversation, as data. Running them, and
//! asking the compositor for its windows, is behind `Executor` and `Windows`:
//! window focus goes through the compositor abstraction (`wm.focus`), never
//! through agentctl talking to a compositor's IPC.

use std::collections::HashMap;
use std::path::Path;

use super::describe::{Kind, Session};
use super::processes::{Processes, ancestors, attach_pids};

/// One action of a plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Run a command to the end; a failure stops the plan.
    Run { argv: Vec<String>, cwd: String },
    /// Wait until the process exits.
    WaitExit { pid: u32 },
    /// Ask the process to stop (SIGTERM).
    Terminate { pid: u32 },
    /// Start a command detached from agentctl (a terminal window).
    Spawn { argv: Vec<String>, cwd: String },
    /// Bring the window with this compositor address to the front.
    FocusWindow { address: String },
}

impl Step {
    /// The step as a line a person can read.
    pub fn describe(&self) -> String {
        match self {
            Self::WaitExit { pid } => format!("wait for pid {pid}"),
            Self::Terminate { pid } => format!("SIGTERM {pid}"),
            Self::FocusWindow { address } => format!("focus window {address}"),
            Self::Run { argv, .. } | Self::Spawn { argv, .. } => shell_join(argv),
        }
    }
}

/// Runs the steps of a plan; the real one belongs to the binary, the
/// compositor-facing steps to the compositor abstraction.
pub trait Executor {
    type Error;

    fn execute(&self, step: &Step) -> Result<(), Self::Error>;
}

/// A compositor window, as much as finding a conversation needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub pid: u32,
    pub address: String,
    pub title: String,
}

/// The windows of the compositor; empty when there is none.
pub trait Windows {
    fn windows(&self) -> Vec<Window>;
}

/// How a terminal is started in a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Terminal {
    /// `xdg-terminal-exec` at this path.
    XdgExec(String),
    /// `foot`, the fallback.
    Foot,
}

impl Terminal {
    /// The command line that opens a terminal in `cwd` running `command`.
    pub fn argv(&self, cwd: &str, command: &[String]) -> Vec<String> {
        let mut argv = match self {
            Self::XdgExec(path) => vec![path.clone(), format!("--dir={cwd}")],
            Self::Foot => vec!["foot".to_string(), "-D".to_string(), cwd.to_string()],
        };
        argv.extend_from_slice(command);
        argv
    }
}

/// The programs a plan starts: the `claude` binary and a terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launcher {
    pub claude: String,
    pub terminal: Terminal,
}

impl Launcher {
    /// `AGENTCTL_CLAUDE` or `claude` on `PATH` or plain `claude`; `xdg-terminal-exec`
    /// on `PATH` or `foot`. Both come from the maps given, never from the process.
    pub fn detect(env: &HashMap<String, String>) -> Self {
        let on_path = |name: &str| {
            let path = env.get("PATH")?;
            std::env::split_paths(path)
                .map(|directory| directory.join(name))
                .find(|candidate| is_executable(candidate))
                .map(|found| found.to_string_lossy().into_owned())
        };
        Self {
            claude: env
                .get("AGENTCTL_CLAUDE")
                .filter(|text| !text.is_empty())
                .cloned()
                .or_else(|| on_path("claude"))
                .unwrap_or_else(|| "claude".to_string()),
            terminal: on_path("xdg-terminal-exec").map_or(Terminal::Foot, Terminal::XdgExec),
        }
    }

    fn resume_in_background(&self, session: &Session, message: &str) -> Step {
        let mut argv = vec![self.claude.clone(), "--bg".into(), "--resume".into()];
        argv.push(session.session_id.clone());
        argv.push(message.to_string());
        Step::Run {
            argv,
            cwd: session.cwd.clone(),
        }
    }

    fn spawn_in_terminal(&self, session: &Session, command: Vec<String>) -> Step {
        Step::Spawn {
            argv: self.terminal.argv(&session.cwd, &command),
            cwd: session.cwd.clone(),
        }
    }
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// A command line quoted the way a shell reads it back.
fn shell_join(argv: &[String]) -> String {
    let safe = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|char| char.is_ascii_alphanumeric() || "_@%+=:,./-".contains(char))
    };
    argv.iter()
        .map(|arg| {
            if safe(arg) {
                arg.clone()
            } else {
                format!("'{}'", arg.replace('\'', "'\"'\"'"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The steps that restart a conversation under the new login and send `message`.
pub fn continue_plan(session: &Session, message: &str, launcher: &Launcher) -> Vec<Step> {
    if !session.live {
        return vec![launcher.resume_in_background(session, message)];
    }
    let wait = Step::WaitExit { pid: session.pid };
    match session.kind {
        Kind::Bg => {
            let job = if session.job_id.is_empty() {
                &session.session_id
            } else {
                &session.job_id
            };
            vec![
                Step::Run {
                    argv: vec![launcher.claude.clone(), "stop".into(), job.clone()],
                    cwd: session.cwd.clone(),
                },
                wait,
                launcher.resume_in_background(session, message),
            ]
        }
        Kind::Interactive => vec![
            Step::Terminate { pid: session.pid },
            wait,
            launcher.spawn_in_terminal(
                session,
                vec![
                    launcher.claude.clone(),
                    "--resume".into(),
                    session.session_id.clone(),
                    message.to_string(),
                ],
            ),
        ],
    }
}

/// Claude Code titles its terminal with the viewed conversation's name after a status glyph.
fn without_title_mark(title: &str) -> &str {
    title
        .trim_start_matches(|char: char| {
            !char.is_alphanumeric() && char != '_' && !char.is_whitespace()
        })
        .trim_start()
}

/// The address of the window already showing this conversation: the window of
/// a process that runs it (or that one's ancestors), else one titled with its name.
pub fn find_window(
    session: &Session,
    windows: &[Window],
    processes: &dyn Processes,
) -> Option<String> {
    let by_pid: HashMap<u32, &str> = windows
        .iter()
        .filter(|window| !window.address.is_empty())
        .map(|window| (window.pid, window.address.as_str()))
        .collect();
    let mut targets = attach_pids(session, processes);
    if session.live && session.kind == Kind::Interactive {
        targets.push(session.pid);
    }
    let by_process = targets
        .into_iter()
        .flat_map(|pid| ancestors(processes, pid))
        .find_map(|ancestor| by_pid.get(&ancestor).copied());
    if let Some(address) = by_process {
        return Some(address.to_string());
    }
    let name = session.name.trim();
    if name.is_empty() {
        return None;
    }
    windows
        .iter()
        .find(|window| without_title_mark(&window.title).trim() == name)
        .map(|window| window.address.clone())
}

/// Why a conversation cannot be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// It runs in a terminal whose window cannot be found; a second copy of
    /// the same interactive conversation would fight the first.
    WindowNotFound,
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WindowNotFound => formatter
                .write_str("the conversation is open in a terminal, but its window was not found"),
        }
    }
}

impl std::error::Error for OpenError {}

/// Focus the window with this conversation, or open it in a new terminal.
pub fn open_plan(
    session: &Session,
    new_window: bool,
    windows: &dyn Windows,
    processes: &dyn Processes,
    launcher: &Launcher,
) -> Result<Vec<Step>, OpenError> {
    let interactive = session.live && session.kind == Kind::Interactive;
    let wants_existing = !new_window || interactive;
    if wants_existing && let Some(address) = find_window(session, &windows.windows(), processes) {
        return Ok(vec![Step::FocusWindow { address }]);
    }
    let command = if !session.live {
        vec![
            launcher.claude.clone(),
            "--resume".into(),
            session.session_id.clone(),
        ]
    } else if session.kind == Kind::Bg {
        let job = if session.job_id.is_empty() {
            &session.session_id
        } else {
            &session.job_id
        };
        vec![launcher.claude.clone(), "attach".into(), job.clone()]
    } else {
        return Err(OpenError::WindowNotFound);
    };
    Ok(vec![launcher.spawn_in_terminal(session, command)])
}
