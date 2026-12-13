//! `rachi-fake-niri <socket>`: the fake niri as a process, for tools that must
//! not link this crate (GPL). It prints the socket path when it listens, then
//! reads commands on stdin, one per line, and stops when stdin closes:
//!
//! - `spawn <app_id>` opens a window and prints its id;
//! - `close <id>` closes it and prints `ok`.
//!
//! Anything else is answered `error: ...`. A SIGTERM ends the process at once
//! (no unsafe code here to catch it); close stdin to end it cleanly.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use rachi_niri_bridge::fake::FakeNiri;

const WINDOW_TITLE: &str = "fake window";

fn main() -> ExitCode {
    let Some(socket) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: rachi-fake-niri <socket path>");
        return ExitCode::from(2);
    };
    match run(&socket) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rachi-fake-niri: {error}");
            ExitCode::from(1)
        }
    }
}

fn run(socket: &std::path::Path) -> io::Result<()> {
    let fake = FakeNiri::start_at(socket)?;
    let mut output = io::stdout().lock();
    writeln!(output, "{}", fake.socket_path().display())?;
    output.flush()?;
    for line in io::stdin().lock().lines() {
        writeln!(output, "{}", answer(&fake, &line?))?;
        output.flush()?;
    }
    Ok(())
}

fn answer(fake: &FakeNiri, line: &str) -> String {
    let mut words = line.split_whitespace();
    match (words.next(), words.next(), words.next()) {
        (Some("spawn"), Some(app_id), None) => fake.spawn_window(app_id, WINDOW_TITLE).to_string(),
        (Some("close"), Some(id), None) => match id.parse() {
            Ok(id) => {
                fake.close_window(id);
                "ok".to_owned()
            }
            Err(_) => format!("error: not a window id: {id}"),
        },
        _ => format!("error: unknown command: {line}"),
    }
}
