//! The graphical session: niri of a user, started by greetd with
//! `niri-session` (the user `live` of the live image, or the user of an
//! installed system); the user's service manager, and the shell turned on the
//! way a user does it.

use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::Agent;
use serde_json::Value;

use super::{ask, shell};

pub const SESSION_USER: &str = "live";
pub const SESSION_LIMIT: Duration = Duration::from_secs(180);
/// How long one command of the helpers below may take.
const COMMAND_LIMIT: Duration = Duration::from_secs(60);

/// What the session of the user holds that a program in it needs.
pub struct Session {
    pub user: String,
    pub runtime_dir: String,
    pub niri_socket: String,
    pub wayland_display: String,
}

impl Session {
    /// The start of a command that runs as the session user, with the
    /// session's environment; more `NAME=value` pairs may follow it.
    pub fn as_user(&self) -> String {
        format!(
            "sudo -u {user} env XDG_RUNTIME_DIR={runtime} NIRI_SOCKET={socket} \
             WAYLAND_DISPLAY={display}",
            user = self.user,
            runtime = self.runtime_dir,
            socket = self.niri_socket,
            display = self.wayland_display,
        )
    }

    /// The start of a command that talks to the user's own service manager.
    pub fn as_user_of_the_manager(&self) -> String {
        format!(
            "sudo -u {user} env XDG_RUNTIME_DIR={runtime} \
             DBUS_SESSION_BUS_ADDRESS=unix:path={runtime}/bus",
            user = self.user,
            runtime = self.runtime_dir,
        )
    }
}

/// Runs a command as the session user, with the session's environment.
pub fn in_session(
    agent: &mut Agent,
    session: &Session,
    command: &str,
    limit: Duration,
) -> (Option<i32>, String) {
    let script = format!("{} {command} 2>&1", session.as_user());
    shell(agent, &script, limit)
}

/// Waits until niri of the live image's user answers on its socket and has an
/// output, and returns what a client needs to reach it.
pub fn wait_for_session(agent: &mut Agent) -> Session {
    wait_for_session_of(agent, SESSION_USER)
}

/// The same, for the session of `user`.
pub fn wait_for_session_of(agent: &mut Agent, user: &str) -> Session {
    let started = Instant::now();
    loop {
        let found = ask(
            agent,
            &format!(
                "dir=/run/user/$(id -u {user}); cd \"$dir\" 2>/dev/null || exit 0; \
                 socket=$(ls niri*.sock 2>/dev/null | head -n 1); \
                 display=$(ls 2>/dev/null | grep -E '^wayland-[0-9]+$' | head -n 1); \
                 [ -n \"$socket\" ] && [ -n \"$display\" ] && echo \"$dir $socket $display\"; exit 0"
            ),
        );
        let parts: Vec<&str> = found.split(' ').collect();
        if let [runtime_dir, socket, display] = parts[..] {
            let session = Session {
                user: user.to_owned(),
                niri_socket: format!("{runtime_dir}/{socket}"),
                wayland_display: display.to_owned(),
                runtime_dir: runtime_dir.to_owned(),
            };
            let (_, outputs) =
                in_session(agent, &session, "niri msg outputs", Duration::from_secs(30));
            if outputs.contains("Output") {
                return session;
            }
        }
        assert!(
            started.elapsed() < SESSION_LIMIT,
            "the niri session of {user} was not up within {SESSION_LIMIT:?}"
        );
        sleep(Duration::from_secs(2));
    }
}

/// The unit of `rachi-mod-shell-rachi` that runs the shell.
pub const SHELL_UNIT: &str = "rachi-shell.service";

/// The shells `rachi module list` says are enabled.
pub fn enabled_shells(agent: &mut Agent) -> Vec<String> {
    let (code, text) = shell(
        agent,
        "rachi module list --kind shell --json",
        COMMAND_LIMIT,
    );
    assert_eq!(code, Some(0), "`rachi module list` failed:\n{text}");
    let list: Value = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("`rachi module list --json` is no JSON ({error}):\n{text}"));
    list["modules"]
        .as_array()
        .expect("the list has modules")
        .iter()
        .filter(|module| module["enabled"] == true)
        .filter_map(|module| module["address"].as_str().map(str::to_owned))
        .collect()
}

/// A command for the user's own service manager.
pub fn user_manager(agent: &mut Agent, session: &Session, command: &str) -> (Option<i32>, String) {
    let script = format!(
        "{} systemctl --user {command} 2>&1",
        session.as_user_of_the_manager()
    );
    shell(agent, &script, COMMAND_LIMIT)
}

/// Turns `module` on the way a user does: the module through `rachi module
/// enable`, as root, then its unit in the user's session.
pub fn enable_shell(agent: &mut Agent, session: &Session, module: &str) {
    let (code, said) = shell(
        agent,
        &format!("rachi module enable {module} --json"),
        COMMAND_LIMIT,
    );
    println!("== rachi module enable {module}\n{said}");
    assert_eq!(code, Some(0), "{module} was not enabled:\n{said}");
    let (code, said) = user_manager(agent, session, &format!("enable --now {SHELL_UNIT}"));
    assert_eq!(code, Some(0), "{SHELL_UNIT} was not started:\n{said}");
}
