//! The window manager contract on the real niri: the live image's session of
//! the `live` user, with the cases of `rachi_wm::contract` run against it
//! through `rachi-niri-bridge` by `rachi-wm-contract`.
//!
//! Needs a test image, QEMU and OVMF, and the two test-only programs built
//! from the working copy (`VMTEST_PROGRAMS`), so the scenario is ignored by
//! default; `scripts/vmtest-live.sh` runs it.

mod common;

use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::Agent;

use common::files::put;
use common::{ask, live_machine_of, power_off, required_path, shell};

const SESSION_USER: &str = "live";
const PROGRAMS: [&str; 2] = ["rachi-wm-contract", "rachi-niri-bridge"];
const PROGRAM_DIRECTORY: &str = "/usr/local/bin";
const SESSION_LIMIT: Duration = Duration::from_secs(180);
/// Fifteen seconds for every window of every case, and there are many cases.
const CONTRACT_LIMIT: Duration = Duration::from_secs(900);

/// What the session of the user holds that a program in it needs.
struct Session {
    runtime_dir: String,
    niri_socket: String,
    wayland_display: String,
}

/// Runs a command as the session user, with the session's environment.
fn in_session(
    agent: &mut Agent,
    session: &Session,
    command: &str,
    limit: Duration,
) -> (Option<i32>, String) {
    let script = format!(
        "sudo -u {SESSION_USER} env XDG_RUNTIME_DIR={runtime} NIRI_SOCKET={socket} \
         WAYLAND_DISPLAY={display} RACHI_NIRI_BRIDGE={PROGRAM_DIRECTORY}/rachi-niri-bridge \
         {command} 2>&1",
        runtime = session.runtime_dir,
        socket = session.niri_socket,
        display = session.wayland_display,
    );
    shell(agent, &script, limit)
}

/// Waits until niri of the user answers on its socket and has an output, and
/// returns what a client needs to reach it.
fn wait_for_session(agent: &mut Agent) -> Session {
    let started = Instant::now();
    loop {
        let found = ask(
            agent,
            &format!(
                "dir=/run/user/$(id -u {SESSION_USER}); cd \"$dir\" 2>/dev/null || exit 0; \
                 socket=$(ls niri*.sock 2>/dev/null | head -n 1); \
                 display=$(ls 2>/dev/null | grep -E '^wayland-[0-9]+$' | head -n 1); \
                 [ -n \"$socket\" ] && [ -n \"$display\" ] && echo \"$dir $socket $display\""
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

#[test]
#[ignore = "needs a test image, QEMU, OVMF and the programs of the working copy: scripts/vmtest-live.sh runs it"]
fn wm_contract_niri() {
    let (mut scenario, mut agent) = live_machine_of("wm_contract_niri", |spec| {
        // The compositor needs a 3D card to draw on; the disk is not used.
        spec.accelerated_3d = true;
        spec.disk_gb = 1;
    });
    let built: PathBuf = required_path("VMTEST_PROGRAMS");
    for program in PROGRAMS {
        put(
            &mut agent,
            &built.join(program),
            &format!("{PROGRAM_DIRECTORY}/{program}"),
            0o755,
        );
    }

    let session = wait_for_session(&mut agent);
    println!("niri of {SESSION_USER}: {}", session.niri_socket);

    let (code, table) = in_session(
        &mut agent,
        &session,
        &format!("{PROGRAM_DIRECTORY}/rachi-wm-contract"),
        CONTRACT_LIMIT,
    );
    println!("== wm contract on niri\n{table}");
    assert_eq!(
        code,
        Some(0),
        "a case of the contract failed on niri:\n{table}"
    );

    power_off(&mut scenario, agent);
}
