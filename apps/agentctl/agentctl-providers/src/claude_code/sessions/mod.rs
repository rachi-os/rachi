//! Live Claude Code conversations, the limit and login stops in their
//! transcripts, and the plans that continue or open them.
//!
//! Everything that touches the outside world is a seam: processes (`Processes`,
//! the real one reads `/proc`), windows (`Windows`) and running a plan
//! (`Executor`). Per spec 10.2 window focus goes through the compositor
//! abstraction, so the compositor-facing implementations live outside this
//! module; here a plan is plain data (`Step`).

mod describe;
mod plan;
mod processes;
mod stops;
#[cfg(test)]
mod tests;
mod transcript;

use std::path::{Path, PathBuf};

pub use describe::{Kind, OfflineRecord, Session, SessionInfo, clip, list_sessions, offline};
pub use plan::{
    Executor, Launcher, OpenError, Step, Terminal, Window, Windows, continue_plan, find_window,
    open_plan,
};
pub use processes::{ProcFs, Process, Processes, attach_pids};
pub use stops::{Activity, Stop, activity, limit_stop, login_stop};
pub use transcript::{
    TAIL_BYTES, TailFacts, find_transcript, first_prompt, last_entry, prompt_text, tail_facts,
};

/// The folders of Claude Code's own state that conversations live in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionDirs {
    /// `sessions/*.json`: one file per running conversation.
    pub sessions: PathBuf,
    /// `projects/<slug>/<session id>.jsonl`: the transcripts.
    pub projects: PathBuf,
    /// `jobs/<job id>/state.json`: what the agents view knows about a job.
    pub jobs: PathBuf,
}

impl SessionDirs {
    /// The three folders under Claude Code's config directory (`~/.claude`).
    pub fn new(claude_dir: &Path) -> Self {
        Self {
            sessions: claude_dir.join("sessions"),
            projects: claude_dir.join("projects"),
            jobs: claude_dir.join("jobs"),
        }
    }
}
