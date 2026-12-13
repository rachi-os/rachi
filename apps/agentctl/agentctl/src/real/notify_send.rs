//! Desktop notifications through `notify-send` (libnotify).
//!
//! A plain notification is fire and forget. One with buttons waits in a thread of its own
//! for the person's choice and hands it to the daemon through a channel (`Message`): the
//! notifier cannot hold the service it is a seam of.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;

use agentctl_providers::claude_code::service::{Ask, Followup, Notifier, Urgency};

use super::search_path::find_program;

const APP_NAME: &str = "agentctl";

/// A button was pressed: the daemon calls `Service::follow_up` with it.
pub struct Pressed {
    pub followup: Followup,
    pub choice: String,
}

pub struct NotifySend {
    program: Option<PathBuf>,
    path: String,
    pressed: Sender<Pressed>,
}

impl NotifySend {
    pub fn new(path: &str, pressed: Sender<Pressed>) -> Self {
        Self {
            program: find_program("notify-send", path),
            path: path.to_string(),
            pressed,
        }
    }

    fn command(&self, program: &PathBuf, urgency: &str) -> Command {
        let mut command = Command::new(program);
        command
            .args(["-a", APP_NAME, "-u", urgency])
            .env("PATH", &self.path)
            .stdin(Stdio::null());
        command
    }
}

impl Notifier for NotifySend {
    fn send(&self, title: &str, body: &str, urgency: Urgency) {
        let Some(program) = &self.program else {
            eprintln!("{title}: {body}");
            return;
        };
        let word = match urgency {
            Urgency::Normal => "normal",
            Urgency::Critical => "critical",
        };
        let child = self
            .command(program, word)
            .args([title, body])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = child {
            thread::spawn(move || drop(child.wait()));
        }
    }

    fn ask(&self, ask: Ask) {
        let Some(program) = self.program.clone() else {
            eprintln!("{}: {}", ask.title, ask.body);
            return;
        };
        let mut with_actions = self.command(&program, "critical");
        with_actions.arg("--wait");
        for (id, label) in &ask.actions {
            with_actions.arg(format!("--action={id}={label}"));
        }
        with_actions.args([&ask.title, &ask.body]);
        let mut plain = self.command(&program, "critical");
        plain.args([&ask.title, &ask.body]);
        let pressed = self.pressed.clone();
        thread::spawn(move || {
            let answer = with_actions.stderr(Stdio::null()).output();
            let choice = match &answer {
                Ok(output) if output.status.success() => {
                    String::from_utf8_lossy(&output.stdout).trim().to_string()
                }
                _ => {
                    // This notify-send has no buttons: show the text alone.
                    drop(plain.stdout(Stdio::null()).stderr(Stdio::null()).status());
                    return;
                }
            };
            if ask.actions.iter().any(|(id, _)| *id == choice) {
                drop(pressed.send(Pressed {
                    followup: ask.followup,
                    choice,
                }));
            }
        });
    }
}
