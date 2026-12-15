//! The graphical session of the live image: niri of the user `live`, started
//! by greetd with `niri-session`.

use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::Agent;

use super::{ask, shell};

pub const SESSION_USER: &str = "live";
pub const SESSION_LIMIT: Duration = Duration::from_secs(180);

/// What the session of the user holds that a program in it needs.
pub struct Session {
    pub runtime_dir: String,
    pub niri_socket: String,
    pub wayland_display: String,
}

impl Session {
    /// The start of a command that runs as the session user, with the
    /// session's environment; more `NAME=value` pairs may follow it.
    pub fn as_user(&self) -> String {
        format!(
            "sudo -u {SESSION_USER} env XDG_RUNTIME_DIR={runtime} NIRI_SOCKET={socket} \
             WAYLAND_DISPLAY={display}",
            runtime = self.runtime_dir,
            socket = self.niri_socket,
            display = self.wayland_display,
        )
    }

    /// The start of a command that talks to the user's own service manager.
    pub fn as_user_of_the_manager(&self) -> String {
        format!(
            "sudo -u {SESSION_USER} env XDG_RUNTIME_DIR={runtime} \
             DBUS_SESSION_BUS_ADDRESS=unix:path={runtime}/bus",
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

/// Waits until niri of the user answers on its socket and has an output, and
/// returns what a client needs to reach it.
pub fn wait_for_session(agent: &mut Agent) -> Session {
    let started = Instant::now();
    loop {
        let found = ask(
            agent,
            &format!(
                "dir=/run/user/$(id -u {SESSION_USER}); cd \"$dir\" 2>/dev/null || exit 0; \
                 socket=$(ls niri*.sock 2>/dev/null | head -n 1); \
                 display=$(ls 2>/dev/null | grep -E '^wayland-[0-9]+$' | head -n 1); \
                 [ -n \"$socket\" ] && [ -n \"$display\" ] && echo \"$dir $socket $display\"; exit 0"
            ),
        );
        let parts: Vec<&str> = found.split(' ').collect();
        if let [runtime_dir, socket, display] = parts[..] {
            let session = Session {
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
            "the niri session of {SESSION_USER} was not up within {SESSION_LIMIT:?}"
        );
        sleep(Duration::from_secs(2));
    }
}
