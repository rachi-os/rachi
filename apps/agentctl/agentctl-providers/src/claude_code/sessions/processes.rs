//! Processes behind a seam: tests inject them, the real one reads `/proc`.

use std::path::PathBuf;

use super::describe::Session;

/// A running process: its id and command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub argv: Vec<String>,
}

/// What agentctl needs to know about processes.
pub trait Processes {
    /// Whether the process exists; a pid of zero never does.
    fn alive(&self, pid: u32) -> bool;
    /// Every process with its command line.
    fn list(&self) -> Vec<Process>;
    /// The parent of a process, `0` when unknown.
    fn parent(&self, pid: u32) -> u32;
}

/// The real thing: `/proc` of this machine.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcFs;

fn proc_path(pid: u32, leaf: &str) -> PathBuf {
    PathBuf::from("/proc").join(pid.to_string()).join(leaf)
}

impl Processes for ProcFs {
    fn alive(&self, pid: u32) -> bool {
        pid > 0 && proc_path(pid, "stat").exists()
    }

    fn list(&self) -> Vec<Process> {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| {
                let pid: u32 = entry.ok()?.file_name().to_str()?.parse().ok()?;
                let raw = std::fs::read(proc_path(pid, "cmdline")).ok()?;
                let argv = raw
                    .split(|byte| *byte == 0)
                    .filter(|arg| !arg.is_empty())
                    .map(|arg| String::from_utf8_lossy(arg).into_owned())
                    .collect();
                Some(Process { pid, argv })
            })
            .collect()
    }

    fn parent(&self, pid: u32) -> u32 {
        let Ok(stat) = std::fs::read_to_string(proc_path(pid, "stat")) else {
            return 0;
        };
        stat.rsplit_once(')')
            .and_then(|(_, rest)| rest.split_whitespace().nth(1))
            .and_then(|text| text.parse().ok())
            .unwrap_or(0)
    }
}

/// The process and its parents up to (not including) init; capped at 64 so a
/// loop in the data cannot hang.
pub(super) fn ancestors(processes: &dyn Processes, pid: u32) -> Vec<u32> {
    let mut chain = Vec::new();
    let mut current = pid;
    while current > 1 && chain.len() < 64 {
        chain.push(current);
        current = processes.parent(current);
    }
    chain
}

/// Processes running `claude attach` for this conversation: by job id,
/// session id, its first eight characters or its name.
pub fn attach_pids(session: &Session, processes: &dyn Processes) -> Vec<u32> {
    let short_id: String = session.session_id.chars().take(8).collect();
    let names = [
        &session.job_id,
        &session.session_id,
        &short_id,
        &session.name,
    ];
    processes
        .list()
        .into_iter()
        .filter(|process| {
            let Some(position) = process.argv.iter().position(|arg| arg == "attach") else {
                return false;
            };
            process
                .argv
                .get(position + 1)
                .is_some_and(|target| !target.is_empty() && names.contains(&target))
        })
        .map(|process| process.pid)
        .collect()
}
