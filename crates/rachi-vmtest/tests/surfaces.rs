//! The shell in a running session, at the level of processes and surfaces:
//! which outputs have a surface of the shell, and what stays up when the
//! shell or a plugin service dies. Nothing here looks at a picture: how the
//! shell looks is compared with goldens elsewhere, once there is a design.
//!
//! `shell_smoke` (05, 09): every output has a surface of the shell; a plugin
//! service killed, then the shell killed, leave the same niri process and the
//! same session, and each comes back by its own unit. Every subject is seen
//! alive right before it is killed, so that nothing passes on a dead one.
//! The state `none` runs the part about the plugin service only: such a
//! service needs no shell (05.3), so its death must not take the session
//! down there either, and no surface of a shell may appear. Killing the shell
//! means nothing where none runs.
//!
//! `two_outputs_are_listed_by_wm_outputs` is the harness for scenarios about
//! several outputs (`bar_multi_monitor`): the machine's video card has two
//! displays, the second is plugged in and out while the session runs. What
//! lists the outputs is our own interface, `rachi wm state` answered by
//! `rachi-wmd` of the working copy, and the surfaces of the shell are counted
//! per output. With `none` the same outputs are listed (the list is the
//! window manager's and may not depend on a shell) and no output has a
//! surface of a shell.
//!
//! The bar (`bar_multi_monitor`, 05.10): with `rachi` every output also has
//! exactly one layer surface of the namespace `rachi-bar`, through the same
//! plugging, killing and unplugging. That the bar keeps its zone free is seen
//! on a window: one terminal is opened on each output, the shell is stopped
//! and the tile of each grows by the thickness of the bar, the shell is
//! started and each is back at its height. Nothing is known about the gaps
//! of the compositor that way. With `none` there is no bar and no window is
//! opened: there is no zone to measure.
//!
//! The island (D-007), with `rachi`, on the same machine and the same two
//! windows. The machine's pointer presses the end island of an output, which
//! opens the section "controls": a layer surface of the namespace
//! `rachi-island` appears on that output and the tiles keep their height.
//! When the end island has nothing to show in the machine it is not on the
//! bar, and its sections are offered by the central island: the scenario
//! says so and presses that one, which opens its own section "music" (any
//! section will do: only the surface is looked at). A press inside keeps the island; Escape
//! after it closes it; a press on a window after a press inside closes it;
//! an island pressed on the other output is the only one there. What Escape
//! and a press on a window do to an island that was never pressed inside is
//! printed and not asserted: the compositor decides who has the keyboard
//! then. The pointer is the hypervisor's tablet and the keys are the
//! hypervisor's keyboard, as in `frame.rs`. The tablet's area is all outputs
//! together: QEMU passes an `input-send-event` without a device to the USB
//! tablet unscaled, and niri lays an absolute pointer that is not a tablet
//! tool over the rectangle holding every output. The scenario proves it
//! before it relies on it: a press on the window of each output must give
//! that output the focus. When an island does not open, what the shell
//! wrote to the journal about its islands and sections is printed. When the
//! central island does not open either, the scenario finds out how far a
//! press gets before it fails (`where_the_presses_go`): the packages of the
//! image, every layer surface, a strip of another Quickshell on the layer of
//! the bar pressed the same way (`press-probe-layer.qml`, with the events of
//! `wl_pointer` it was sent), the bar started again with `WAYLAND_DEBUG` and
//! pressed, and a picture of the output.
//!
//! `notifications_end_to_end` (D-008): a real `notify-send` to `rachi-notifyd`, the centre of the shell
//! (an event on its face, a card with an action pressed by the machine's pointer, where the shell's journal
//! says it is), do not disturb, and the binds of the session for notifications pressed on the machine's
//! keyboard. One output, no `rachi-wmd`.
//!
//! How the second output is made: QEMU's video card gets `max_outputs=2`, so
//! the guest's kernel has a second connector. The off-screen display of the
//! harness plugs a monitor into the first only, so the scenario forces the
//! second one on and off through the kernel (`/sys/class/drm/<connector>/status`)
//! and sends the change event of the card: for the compositor that is a
//! monitor plugged in and pulled out. niri has no means of its own for this:
//! no command of `niri msg` makes an output (`niri msg output` only
//! configures one that is connected), and its headless backend is not
//! reachable from a session.
//!
//! Needs a test image, QEMU, OVMF and the programs of the working copy, so
//! the scenarios are ignored by default; `scripts/vmtest-live.sh` runs them.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::{Agent, ShellKind, vmtest};
use serde_json::Value;

use common::files::put;
use common::plugins::{
    PROGRAM_DIRECTORY, install_and_enable, package, start_wmd, unit_of, user_json,
};
use common::session::{
    SESSION_USER, SHELL_UNIT, Session, enable_shell, in_session, user_manager, wait_for_session,
};
use common::{Scenario, ask, live_machine_of, power_off, required_path, shell};

const LIMIT: Duration = Duration::from_secs(60);
/// The namespace of the layer surfaces of `apps/rachi-shell/shell.qml`.
const SHELL_NAMESPACE: &str = "rachi-shell";
/// The namespace of a bar (`Rachi.Shell.Surfaces`, `BarSurface`).
const BAR_NAMESPACE: &str = "rachi-bar";
/// The zone the default bar keeps free: `islands` of size `m`, 32 px and the margin of 8 (D-006).
const BAR_ZONE: f64 = 40.0;
/// The class of the windows the zone of the bar is measured on, before the number of the output.
const ZONE_WINDOW: &str = "rachi-bar-zone-";
/// The namespace of an open island (`Rachi.Shell.Surfaces`, `IslandSurface`).
const ISLAND_NAMESPACE: &str = "rachi-island";
/// The middle of the default bar from the top of its output: the margin of 8 and half of 32 px.
const ISLAND_MIDDLE: f64 = 24.0;
/// The header of an open island from the top of its output: it has no control but the close button at its end.
const INSIDE_ISLAND: f64 = 30.0;
/// A point of the end island from the end of its output: the margin of 8 and the round end of the capsule.
const END_ISLAND: f64 = 24.0;
/// The header of the open end island from the end of its output: the island is 400 px wide.
const INSIDE_END_ISLAND: f64 = 300.0;
/// How long the end island is given to open before the centre is taken to hold its sections.
/// How far apart the presses that look for the bar are, and how deep into the output they go: a step
/// well under the height of an island, a depth of a few bars.
const BAR_SEARCH_STEP: f64 = 6.0;
const BAR_SEARCH_DEPTH: f64 = 160.0;
/// Whether a layer surface of another program beside the shell is a known gap. It was while the session
/// had no compositor configuration of ours and niri's own default one started a bar of another project
/// in every session. The configuration of the session (spec 08.1, `rachi-mod-wm-niri`) starts nothing,
/// so a layer surface of another program in a session of the shell fails the scenario.
const FOREIGN_BAR_IS_KNOWN: bool = false;
/// The bar of another project the image carried as a stand-in: no package, no process and no layer
/// surface of it is left (spec 01.7: a session without `shell.bar` has no bar).
const FORMER_BAR: &str = "waybar";
const END_ISLAND_OPENS: Duration = Duration::from_secs(6);
/// How long the central island is given to open before the scenario finds out where the presses go.
const CENTRAL_ISLAND_OPENS: Duration = Duration::from_secs(12);
/// Where the scenario lays the press probe in the guest when an island did not open: no package has it.
const PRESS_PROBE_DIRECTORY: &str = "/srv/rachi-press-probe";
const PRESS_PROBE_FILE: &str = "press-probe-layer.qml";
/// The probe, carried by the test binary: a shard of CI has the binary and no working copy it could trust.
const PRESS_PROBE: &str = include_str!("../../../apps/rachi-shell/tests/press-probe-layer.qml");
const PRESS_PROBE_NAMESPACE: &str = "rachi-press-probe";
const PRESS_PROBE_LOG: &str = "/tmp/rachi-press-probe.log";
const PRESS_PROBE_PICTURE: &str = "/tmp/rachi-island-not-opened.png";
/// The middle of the probe's strip from the lower edge of its output: the strip is 40 px.
const PRESS_PROBE_MIDDLE: f64 = 20.0;
/// How long the shell started with its protocol written out is left before it is pressed, and twice
/// what is then read of its journal: the journal drops lines of a unit that writes too many in a while.
const JOURNAL_RESTS: Duration = Duration::from_secs(40);
/// How long an island is left alone before it is looked at again.
const ISLAND_SETTLES: Duration = Duration::from_secs(2);
/// A plugin with a service and no rights.
const PLUGIN: &str = "rachi.fixture-smoke";
/// What its unit runs: `rachi plugin run-service` becomes the plugin's own program, `service/run`.
const PLUGIN_PROGRAM: &str = "run";
/// How long the absence of something is watched.
const WATCHED: Duration = Duration::from_secs(5);
/// `rachi-wmd` and the bridge it starts: no package has them yet.
const WM_PROGRAMS: [&str; 2] = ["rachi-wmd", "rachi-niri-bridge"];

fn session_json(agent: &mut Agent, session: &Session, command: &str) -> Value {
    let script = format!("{} {command} 2>/dev/null", session.as_user());
    let (code, said) = shell(agent, &script, LIMIT);
    assert_eq!(code, Some(0), "`{command}` failed:\n{said}");
    serde_json::from_str(&said)
        .unwrap_or_else(|cause| panic!("`{command}` printed no JSON ({cause}):\n{said}"))
}

/// The outputs the compositor draws on, by name.
fn compositor_outputs(agent: &mut Agent, session: &Session) -> BTreeSet<String> {
    let outputs = session_json(agent, session, "niri msg --json outputs");
    let outputs = outputs.as_object().expect("niri answers with a map");
    outputs
        .iter()
        .filter(|(_, output)| !output["logical"].is_null())
        .map(|(name, _)| name.clone())
        .collect()
}

/// The output of every layer surface of `namespace`, one entry per surface.
fn surfaces_of(agent: &mut Agent, session: &Session, namespace: &str) -> Vec<String> {
    let layers = session_json(agent, session, "niri msg --json layers");
    let mut outputs: Vec<String> = layers
        .as_array()
        .expect("niri answers with a list")
        .iter()
        .filter(|layer| layer["namespace"] == namespace)
        .map(|layer| layer["output"].as_str().unwrap_or_default().to_owned())
        .collect();
    outputs.sort();
    outputs
}

/// The output of every surface of the shell, one entry per surface: the
/// background surfaces first, then the bars.
fn shell_surfaces(agent: &mut Agent, session: &Session) -> (Vec<String>, Vec<String>) {
    (
        surfaces_of(agent, session, SHELL_NAMESPACE),
        surfaces_of(agent, session, BAR_NAMESPACE),
    )
}

/// Waits until `seen` holds and returns what it saw; panics with `what` and the last answer.
fn wait_until<T: std::fmt::Debug>(
    what: &str,
    mut look: impl FnMut() -> T,
    seen: impl Fn(&T) -> bool,
) -> T {
    let started = Instant::now();
    loop {
        let found = look();
        if seen(&found) {
            return found;
        }
        assert!(
            started.elapsed() < LIMIT,
            "{what}: not within {LIMIT:?}; last seen: {found:?}"
        );
        sleep(Duration::from_millis(500));
    }
}

/// Waits until the shell has exactly one surface and one bar on each of `outputs` and none elsewhere.
fn wait_for_a_surface_on_each(agent: &mut Agent, session: &Session, outputs: &BTreeSet<String>) {
    let expected: Vec<String> = outputs.iter().cloned().collect();
    wait_until(
        &format!("one surface of the shell and one bar on each of {expected:?}"),
        || shell_surfaces(agent, session),
        |(surfaces, bars)| *surfaces == expected && *bars == expected,
    );
}

/// For a whole [`WATCHED`] no output has a surface of a shell.
fn assert_no_shell_surface(agent: &mut Agent, session: &Session) {
    let started = Instant::now();
    while started.elapsed() < WATCHED {
        let (surfaces, bars) = shell_surfaces(agent, session);
        assert!(
            surfaces.is_empty() && bars.is_empty(),
            "a shell has surfaces with no shell enabled: {surfaces:?}, bars {bars:?}"
        );
        sleep(Duration::from_secs(1));
    }
}

/// What must be the same before and after something of the session dies.
#[derive(Debug, PartialEq, Eq)]
struct Alive {
    /// The compositor: its process and when it started.
    niri: String,
    /// The service manager of the user: the same.
    manager: String,
    /// The login session of the user, as logind has it.
    login: String,
    target: String,
}

/// Looks at the session; panics when a part of it is not there at all.
fn alive(agent: &mut Agent, session: &Session) -> Alive {
    let process = |agent: &mut Agent, pattern: &str| {
        let (_, found) = shell(
            agent,
            &format!("ps -o pid=,lstart= -p \"$(pgrep -o -u {SESSION_USER} {pattern})\" | xargs"),
            LIMIT,
        );
        assert!(
            !found.is_empty(),
            "no process `{pattern}` of {SESSION_USER}"
        );
        found
    };
    let niri = process(agent, "-x niri");
    let manager = process(agent, "-x systemd");
    let (_, login) = shell(
        agent,
        &format!(
            "for id in $(loginctl list-sessions --no-legend | awk '$3 == \"{SESSION_USER}\" {{print $1}}'); do \
             loginctl show-session \"$id\" -p Id -p Class -p State -p Type -p Leader | xargs; done | grep Type=wayland"
        ),
        LIMIT,
    );
    assert!(
        login.contains("State=active"),
        "{SESSION_USER} has no active wayland session: {login}"
    );
    let (_, target) = user_manager(agent, session, "is-active graphical-session.target");
    assert_eq!(target, "active", "the graphical session is not up");
    // The compositor answers, not only exists.
    let outputs = compositor_outputs(agent, session);
    assert!(!outputs.is_empty(), "niri draws on no output");
    Alive {
        niri,
        manager,
        login,
        target,
    }
}

/// The main process of a unit of the user that is active right now: seen
/// alive, with the program it runs.
fn running(agent: &mut Agent, session: &Session, unit: &str, program: &str) -> String {
    let (_, state) = user_manager(agent, session, &format!("is-active {unit}"));
    assert_eq!(state, "active", "{unit} does not run");
    let (_, process) = user_manager(
        agent,
        session,
        &format!("show --property MainPID --value {unit}"),
    );
    let (code, command) = shell(agent, &format!("cat /proc/{process}/comm"), LIMIT);
    assert_eq!(
        code,
        Some(0),
        "{unit} is active without its process {process}"
    );
    assert_eq!(command, program, "{unit} runs something else");
    process
}

/// Kills the main process of `unit`, seen alive first, and waits until the
/// unit runs again with another process. Returns the old and the new one.
fn kill_and_wait(
    agent: &mut Agent,
    session: &Session,
    unit: &str,
    program: &str,
) -> (String, String) {
    let old = running(agent, session, unit, program);
    let (code, said) = shell(agent, &format!("kill -KILL {old}"), LIMIT);
    assert_eq!(
        code,
        Some(0),
        "{unit}: process {old} was not killed: {said}"
    );
    let started = Instant::now();
    let new = loop {
        let (_, state) = user_manager(
            agent,
            session,
            &format!("show --property ActiveState,MainPID,NRestarts {unit}"),
        );
        let property = |name: &str| {
            let line = state.lines().find_map(|line| line.strip_prefix(name));
            line.unwrap_or_default().to_owned()
        };
        let process = property("MainPID=");
        if property("ActiveState=") == "active"
            && process != old
            && process != "0"
            && property("NRestarts=") != "0"
        {
            break process;
        }
        assert!(
            started.elapsed() < LIMIT,
            "{unit} did not come back within {LIMIT:?} after its process {old} was killed:\n{state}"
        );
        sleep(Duration::from_millis(500));
    };
    println!(
        "== {unit}: process {old} killed, {new} runs after {} ms",
        started.elapsed().as_millis()
    );
    assert_eq!(running(agent, session, unit, program), new);
    (old, new)
}

#[vmtest(shell = [rachi, none])]
fn shell_smoke(kind: ShellKind) {
    let name = format!("shell_{kind}_shell_smoke");
    let (mut scenario, mut agent) = live_machine_of(&name, |spec| {
        // The compositor needs a 3D card to draw on; the disk is not used.
        spec.accelerated_3d = true;
        spec.disk_gb = 1;
    });
    let session = wait_for_session(&mut agent);
    if let Some(module) = kind.module() {
        enable_shell(&mut agent, &session, module);
    }
    package(&mut agent, PLUGIN, "1.0.0", "{}");
    install_and_enable(&mut agent, &session, PLUGIN);
    let plugin_unit = unit_of(PLUGIN);

    let outputs = compositor_outputs(&mut agent, &session);
    println!("== outputs: {outputs:?}");
    match kind {
        ShellKind::Rachi => wait_for_a_surface_on_each(&mut agent, &session, &outputs),
        ShellKind::None => {
            assert_no_shell_surface(&mut agent, &session);
            assert_no_bar(&mut agent, &session);
        }
    }
    let before = alive(&mut agent, &session);
    println!("== the session: {before:?}");

    // A plugin service dies: the session and the shell are what they were, the unit brings it back.
    let shell_process =
        (kind == ShellKind::Rachi).then(|| running(&mut agent, &session, SHELL_UNIT, "quickshell"));
    kill_and_wait(&mut agent, &session, &plugin_unit, PLUGIN_PROGRAM);
    assert_eq!(
        alive(&mut agent, &session),
        before,
        "the session changed when a plugin service died"
    );
    match kind {
        ShellKind::Rachi => {
            let still = running(&mut agent, &session, SHELL_UNIT, "quickshell");
            assert_eq!(
                Some(still),
                shell_process,
                "the shell was restarted when a plugin service died"
            );
            wait_for_a_surface_on_each(&mut agent, &session, &outputs);
        }
        ShellKind::None => assert_no_shell_surface(&mut agent, &session),
    }

    if kind == ShellKind::Rachi {
        // The shell dies: the session and the plugin service are what they were, the unit
        // brings the shell back and every output has its surface again.
        let plugin_process = running(&mut agent, &session, &plugin_unit, PLUGIN_PROGRAM);
        let (old, new) = kill_and_wait(&mut agent, &session, SHELL_UNIT, "quickshell");
        assert_eq!(
            alive(&mut agent, &session),
            before,
            "the session changed when the shell died"
        );
        assert_eq!(
            running(&mut agent, &session, &plugin_unit, PLUGIN_PROGRAM),
            plugin_process,
            "the plugin service was restarted when the shell died"
        );
        wait_for_a_surface_on_each(&mut agent, &session, &outputs);
        let (_, processes) = shell(
            &mut agent,
            &format!("pgrep -u {SESSION_USER} -x quickshell | xargs"),
            LIMIT,
        );
        assert_eq!(
            processes, new,
            "not one Quickshell after the restart (killed: {old})"
        );
    }

    session_daemons_run(&mut agent, &session, kind);

    assert_eq!(compositor_outputs(&mut agent, &session), outputs);
    power_off(&mut scenario, agent);
}

/// Without a shell the session has no bar at all (spec 01.7): for a whole [`WATCHED`] the compositor has
/// no layer surface of any program, the bar the image once carried is no package and no process, and the
/// configuration niri reads is the one of the session, which starts nothing.
fn assert_no_bar(agent: &mut Agent, session: &Session) {
    let started = Instant::now();
    while started.elapsed() < WATCHED {
        let layers = session_json(agent, session, "niri msg --json layers");
        assert_eq!(
            layers,
            Value::Array(Vec::new()),
            "a session without a shell has layer surfaces"
        );
        sleep(Duration::from_secs(1));
    }
    let script = format!(
        "pacman -Qq {FORMER_BAR} 2>/dev/null; pgrep -x {FORMER_BAR}; \
         grep -rn 'spawn-at-startup' /usr/share/rachi/defaults/niri/; true"
    );
    let (_, found) = shell(agent, &script, LIMIT);
    assert_eq!(
        found.trim(),
        "",
        "the image has the former bar, runs it, or its session configuration starts a program"
    );
    println!("== no bar: no layer surface, no package or process of {FORMER_BAR}");
}

/// The user units of the two daemons of 05.1 that belong to no shell, and
/// whether a session starts each by itself: the notification daemon runs in
/// every session since T63, the launcher daemon waits for T62.
const SESSION_DAEMONS: [(&str, &str, bool); 2] = [
    ("rachi-notifyd.service", "notify.sock", true),
    ("rachi-launcherd.service", "launcher.sock", false),
];
/// The summary of the notification the scenario sends over the bus.
const NOTICE: &str = "vmtest-notice";

/// A command of the session user that must end well; its output.
fn as_user(agent: &mut Agent, session: &Session, command: &str) -> String {
    let script = format!("{} {command} 2>&1", session.as_user());
    let (code, said) = shell(agent, &script, LIMIT);
    assert_eq!(code, Some(0), "`{command}` failed:\n{said}");
    said
}

/// `rachi-notifyd` and `rachi-launcherd` in a live session, with the shell
/// enabled and with none: the daemons belong to the base (05.1, 01.7), so
/// both states are the same here. The session starts the notification daemon,
/// the launcher daemon is at rest first; started, each serves its socket, the notification daemon
/// has the name on the session bus, a notification sent over the bus is in
/// what `rachi notify list` reads from the socket, and do not disturb turns.
fn session_daemons_run(agent: &mut Agent, session: &Session, kind: ShellKind) {
    for (unit, _, started_by_the_session) in SESSION_DAEMONS {
        let (_, state) = user_manager(agent, session, &format!("is-active {unit}"));
        println!("== shell = {kind}: {unit} before the scenario starts it: {state}");
        if started_by_the_session {
            assert_ne!(state, "inactive", "the session did not start {unit}");
        } else {
            assert_eq!(state, "inactive", "something starts {unit} already");
        }
        let (code, said) = user_manager(agent, session, &format!("start {unit}"));
        assert_eq!(code, Some(0), "{unit} was not started:\n{said}");
    }
    for (unit, socket, _) in SESSION_DAEMONS {
        let served = format!("test -S {}/rachi/{socket}", session.runtime_dir);
        wait_until(
            &format!("{unit} serves {socket}"),
            || {
                let (code, _) = shell(agent, &served, LIMIT);
                let (_, state) = user_manager(agent, session, &format!("status {unit}"));
                (code, state)
            },
            |(code, _)| *code == Some(0),
        );
    }

    let bus = "busctl --user call org.freedesktop.Notifications /org/freedesktop/Notifications \
               org.freedesktop.Notifications";
    let server = as_user(agent, session, &format!("{bus} GetServerInformation"));
    println!("== the notification server on the session bus: {server}");
    assert!(
        server.contains("rachi-notifyd"),
        "another program has the name: {server}"
    );
    let sent = as_user(
        agent,
        session,
        &format!("{bus} Notify 'susssasa{{sv}}i' vmtest 0 '' {NOTICE} body 0 0 0"),
    );
    let listed = as_user(agent, session, "rachi notify list --json");
    println!(
        "== a notification sent over the bus ({sent}) as `rachi notify list` has it:\n{listed}"
    );
    assert!(
        listed.contains(NOTICE),
        "the notification is not in the daemon's state"
    );
    as_user(agent, session, "rachi notify dnd on --json");
    let quiet = as_user(agent, session, "rachi notify dnd --json");
    println!("== do not disturb after `rachi notify dnd on`: {quiet}");
    let quiet: Value = serde_json::from_str(&quiet).expect("`rachi notify dnd` answers with JSON");
    assert_eq!(
        quiet.get("data").unwrap_or(&quiet)["dnd"],
        true,
        "do not disturb did not turn: {quiet}"
    );
    as_user(agent, session, "rachi notify dnd off --json");

    for (unit, _, _) in SESSION_DAEMONS {
        let (_, state) = user_manager(agent, session, &format!("is-active {unit}"));
        assert_eq!(state, "active", "{unit} did not stay up");
    }
}

/// The program name the notification scenario sends with, and the summaries of what it sends: each its own,
/// so the journal of the shell and `rachi notify list` tell them apart.
const SENDER: &str = "vmtest";
const ON_THE_FACE: &str = "vmtest-face";
const ASKING: &str = "vmtest-asking";
const HELD: &str = "vmtest-held";
const URGENT: &str = "vmtest-urgent";
const PILED: [&str; 2] = ["vmtest-piled-1", "vmtest-piled-2"];
/// The key of the action of [`ASKING`]; `notify-send` prints it when it is invoked.
const ANSWER: &str = "answer";
/// Where `notify-send` of a notification with an action writes, in the guest: its id, then the key invoked.
const SENT_TO: &str = "/tmp/rachi-notify";
/// How long the centre shows a card with actions (D-008); the scenario outlasts it under the pointer.
const CARD_STAYS: Duration = Duration::from_secs(6);
/// The binds of the session for notifications (`dotfiles/apps/niri/base.kdl`), as keys of the machine.
const DISMISS_LAST: &[&str] = &["meta_l", "alt", "comma"];
const DISMISS_ALL: &[&str] = &["meta_l", "shift", "comma"];
const TOGGLE_DND: &[&str] = &["meta_l", "ctrl", "alt", "comma"];

/// The start of a command of the session user that speaks to its session bus, as a program of the session does.
fn on_the_bus(session: &Session) -> String {
    format!(
        "{} DBUS_SESSION_BUS_ADDRESS=unix:path={}/bus",
        session.as_user(),
        session.runtime_dir
    )
}

/// `notify-send` of libnotify, the way a program sends: its id.
fn notify_send(agent: &mut Agent, session: &Session, arguments: &str) -> u32 {
    let script = format!(
        "{} notify-send --print-id --app-name={SENDER} {arguments} 2>&1",
        on_the_bus(session)
    );
    let (code, said) = shell(agent, &script, LIMIT);
    assert_eq!(code, Some(0), "notify-send {arguments} failed:\n{said}");
    said.lines()
        .find_map(|line| line.trim().parse().ok())
        .unwrap_or_else(|| panic!("notify-send printed no id: {said}"))
}

/// `notify-send` of a notification with actions, left waiting for an answer as it does; its id. What it
/// prints goes to [`SENT_TO`]`-<summary>`.
fn notify_send_waiting(agent: &mut Agent, session: &Session, summary: &str, action: &str) -> u32 {
    let file = format!("{SENT_TO}-{summary}");
    ask(
        agent,
        &format!(
            "{} setsid notify-send --print-id --app-name={SENDER} --action={action}=Answer \
             {summary} 'press Answer' </dev/null >{file} 2>&1 &",
            on_the_bus(session)
        ),
    );
    let printed = wait_until(
        &format!("notify-send of {summary} prints its id"),
        || ask(agent, &format!("cat {file}; true")),
        |printed| {
            printed
                .lines()
                .next()
                .is_some_and(|id| id.parse::<u32>().is_ok())
        },
    );
    printed
        .lines()
        .next()
        .unwrap_or_default()
        .parse()
        .unwrap_or_default()
}

/// Whether a `notify-send` that waits for an answer still runs.
fn still_waiting(agent: &mut Agent, summary: &str) -> bool {
    ask(
        agent,
        &format!("pgrep -f '[n]otify-send.* {summary} ' >/dev/null && echo yes; true"),
    ) == "yes"
}

/// The lines of the shell's journal that match `pattern` (extended).
fn shell_lines(agent: &mut Agent, pattern: &str) -> Vec<String> {
    let script = format!(
        "journalctl -b --no-pager -o cat _SYSTEMD_USER_UNIT={SHELL_UNIT} | grep -E '{pattern}'; true"
    );
    shell(agent, &script, LIMIT)
        .1
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Waits for the shell to say a line that matches `pattern`; panics with what it said when it does not.
fn wait_for_the_shell(agent: &mut Agent, what: &str, pattern: &str) -> String {
    let started = Instant::now();
    loop {
        if let Some(line) = shell_lines(agent, pattern).pop() {
            println!("== {what}: the shell said `{line}`");
            return line;
        }
        if started.elapsed() >= LIMIT {
            println!("== the shell said:\n{}", shell_said(agent));
            panic!("{what}: the shell did not say /{pattern}/ within {LIMIT:?}");
        }
        sleep(Duration::from_millis(300));
    }
}

/// A point of an output, across and down.
type Point = (f64, f64);

/// A point of the shell's line `x,y`.
fn point_of(words: &str) -> Point {
    let (across, down) = words
        .split_once(',')
        .unwrap_or_else(|| panic!("no point: {words}"));
    let number = |part: &str| {
        part.trim()
            .parse::<f64>()
            .unwrap_or_else(|_| panic!("no point: {words}"))
    };
    (number(across), number(down))
}

/// A card in the centre as `AlertSection` says it: `island: notification <id> is a card at x,y[, its action
/// <key> at x,y]`, on the island's surface, which covers its output.
struct Card {
    /// A place on the card that answers nothing when pressed.
    at: Point,
    /// The key of its first action and where it is.
    action: Option<(String, Point)>,
}

fn card_line(line: &str) -> Card {
    let (_, rest) = line
        .split_once(" is a card at ")
        .unwrap_or_else(|| panic!("no card: {line}"));
    match rest.split_once(", its action ") {
        None => Card {
            at: point_of(rest),
            action: None,
        },
        Some((card, action)) => {
            let (key, at) = action
                .split_once(" at ")
                .unwrap_or_else(|| panic!("no action: {line}"));
            Card {
                at: point_of(card),
                action: Some((key.to_owned(), point_of(at))),
            }
        }
    }
}

/// The line of `AlertSection`, read as the scenario reads it (no machine needed).
#[test]
fn a_card_line_gives_the_card_and_its_action() {
    let card =
        card_line("island: notification 7 is a card at 68,148, its action answer at 119,198");
    assert_eq!(card.at, (68.0, 148.0));
    assert_eq!(card.action, Some(("answer".to_owned(), (119.0, 198.0))));
    let bare = card_line("island: notification 8 is a card at 600,40");
    assert_eq!(bare.at, (600.0, 40.0));
    assert_eq!(bare.action, None);
}

/// What `rachi notify list --json` says, without its envelope.
fn notify_list(agent: &mut Agent, session: &Session) -> Value {
    let listed = as_user(agent, session, "rachi notify list --json");
    let listed: Value = serde_json::from_str(&listed)
        .unwrap_or_else(|cause| panic!("`rachi notify list` printed no JSON ({cause}):\n{listed}"));
    listed.get("data").cloned().unwrap_or(listed)
}

/// The active notification `id` in the list, if it is active.
fn active(list: &Value, id: u32) -> Option<Value> {
    list["active"]
        .as_array()?
        .iter()
        .find(|entry| entry["id"] == id)
        .cloned()
}

/// Why `id` closed, as the list has it among the recent ones.
fn closed_because(list: &Value, id: u32) -> Option<String> {
    list["recent"]
        .as_array()?
        .iter()
        .find(|entry| entry["id"] == id)
        .and_then(|entry| entry["reason"].as_str().map(str::to_owned))
}

/// Do not disturb as `rachi notify dnd --json` says it.
fn dnd(agent: &mut Agent, session: &Session) -> bool {
    let said = as_user(agent, session, "rachi notify dnd --json");
    let said: Value = serde_json::from_str(&said).expect("`rachi notify dnd` answers with JSON");
    said.get("data").unwrap_or(&said)["dnd"] == true
}

/// Presses a bind of the session on the machine's keyboard.
fn press_bind(scenario: &mut Scenario, keys: &[&str]) {
    println!("== the bind {}", keys.join("+"));
    scenario.vm.press(keys).expect("the bind is pressed");
}

/// Notifications end to end in a live session with the shell (D-008, the placement through the centre, the
/// default). A real `notify-send` of libnotify sends over the session bus to `rachi-notifyd`, and what the
/// shell does is read from its journal: a notification without actions is an event on the face of the central
/// island; one with an action opens the centre into its card, which says where it and its action are; the
/// machine's pointer rests on the card (its time stops: it outlasts its 6 s), a picture is taken, and a press on
/// the action is the key `notify-send` prints. Do not disturb, switched by its bind, holds a normal one (no
/// event, held in the list) and lets a critical one open the centre. The binds dismiss the last one and all
/// of them, which `rachi notify list` and the `notify-send` that waited both see, and switch do not disturb back.
#[test]
#[ignore = "needs a test image, QEMU and OVMF: scripts/vmtest-live.sh runs it"]
fn notifications_end_to_end() {
    let (mut scenario, mut agent) = live_machine_of("notifications_end_to_end", |spec| {
        // The compositor needs a 3D card to draw on; the disk is not used.
        spec.accelerated_3d = true;
        spec.disk_gb = 1;
    });
    let session = wait_for_session(&mut agent);
    let module = ShellKind::Rachi
        .module()
        .expect("the shell `rachi` is a module");
    enable_shell(&mut agent, &session, module);
    let outputs = compositor_outputs(&mut agent, &session);
    wait_for_a_surface_on_each(&mut agent, &session, &outputs);
    let output = outputs.first().expect("the session has an output").clone();
    wait_until(
        "rachi-notifyd serves its socket",
        || {
            ask(
                &mut agent,
                &format!(
                    "test -S {}/rachi/notify.sock && echo yes; true",
                    session.runtime_dir
                ),
            )
        },
        |served| served == "yes",
    );
    wait_for_the_shell(&mut agent, "the bar is up", &format!("bar: on {output} "));
    assert!(
        !dnd(&mut agent, &session),
        "do not disturb is on before the scenario"
    );
    let mut presses = Presses {
        places: places(&mut agent, &session),
        scenario: &mut scenario,
        central: BTreeSet::new(),
        down: BTreeMap::new(),
    };

    // Without actions: an event on the face of the central island, not a card.
    let face = notify_send(
        &mut agent,
        &session,
        &format!("{ON_THE_FACE} 'a line of text'"),
    );
    wait_for_the_shell(
        &mut agent,
        "a notification without actions",
        &format!("island: the event notification-{face} is shown$"),
    );
    let list = notify_list(&mut agent, &session);
    assert!(
        active(&list, face).is_some() || closed_because(&list, face).is_some(),
        "the notification on the face is not in the list:\n{list:#}"
    );

    // With an action: the centre opens into its card; the pointer rests on it, the action answers.
    let asking = notify_send_waiting(&mut agent, &session, ASKING, ANSWER);
    let line = wait_for_the_shell(
        &mut agent,
        "a notification with an action",
        &format!("island: notification {asking} is a card at "),
    );
    let seen = Instant::now();
    let card = card_line(&line);
    let (key, pill) = card.action.expect("the card names its action");
    assert_eq!(key, ANSWER);
    wait_for_islands(&mut agent, &session, "the card in the centre", &[&output]);
    presses.at(&output, card.at.0, card.at.1);
    common::lockscreen::save_screen(&mut agent, &session, "notifications_centre_card");
    sleep((CARD_STAYS + Duration::from_secs(1)).saturating_sub(seen.elapsed()));
    assert_eq!(
        islands(&mut agent, &session),
        [output.as_str()],
        "the card did not outlast its {CARD_STAYS:?} under the pointer"
    );
    presses.at(&output, pill.0, pill.1);
    let printed = wait_until(
        "notify-send prints the action pressed on the card",
        || ask(&mut agent, &format!("cat {SENT_TO}-{ASKING}; true")),
        |printed| printed.lines().any(|line| line == ANSWER),
    );
    println!("== notify-send of {ASKING} printed:\n{printed}");
    wait_for_the_shell(
        &mut agent,
        "the action pressed",
        &format!("island: notification {asking} answered with {ANSWER}$"),
    );
    wait_for_islands(&mut agent, &session, "the card answered", &[]);
    wait_until(
        "notify-send of the answered notification ends",
        || still_waiting(&mut agent, ASKING),
        |waiting| !waiting,
    );

    // Do not disturb by its bind: a normal one is held, a critical one opens the centre.
    press_bind(presses.scenario, TOGGLE_DND);
    wait_until(
        "do not disturb is on after its bind",
        || dnd(&mut agent, &session),
        |on| *on,
    );
    let held = notify_send(&mut agent, &session, &format!("{HELD} 'held back'"));
    let urgent = notify_send(
        &mut agent,
        &session,
        &format!("--urgency=critical {URGENT} 'passes'"),
    );
    wait_for_the_shell(
        &mut agent,
        "a critical notification under do not disturb",
        &format!("island: notification {urgent} is a card at "),
    );
    wait_for_islands(
        &mut agent,
        &session,
        "the critical card in the centre",
        &[&output],
    );
    let held_said = shell_lines(&mut agent, &format!("notification[- ]{held}( |$)"));
    assert_eq!(
        held_said,
        Vec::<String>::new(),
        "do not disturb did not hold a normal one"
    );
    let list = notify_list(&mut agent, &session);
    println!("== under do not disturb, `rachi notify list` has:\n{list:#}");
    if let Some(entry) = active(&list, held) {
        assert_eq!(
            entry["held"], true,
            "a normal one under do not disturb is not held: {entry}"
        );
    } else {
        assert!(
            closed_because(&list, held).is_some(),
            "the held one is not in the list"
        );
    }
    let entry = active(&list, urgent).expect("the critical one is on screen");
    assert_eq!(
        entry["held"], false,
        "do not disturb held a critical one: {entry}"
    );

    // The binds: dismiss the last one (the critical card closes), then all of them.
    press_bind(presses.scenario, DISMISS_LAST);
    let list = wait_until(
        "the last notification is dismissed by its bind",
        || notify_list(&mut agent, &session),
        |list| closed_because(list, urgent).as_deref() == Some("dismissed"),
    );
    assert!(active(&list, urgent).is_none());
    wait_for_islands(&mut agent, &session, "the critical card dismissed", &[]);
    let piled: Vec<u32> = PILED
        .iter()
        .map(|summary| notify_send_waiting(&mut agent, &session, summary, ANSWER))
        .collect();
    wait_until(
        "both notifications with actions are on screen",
        || notify_list(&mut agent, &session),
        |list| piled.iter().all(|id| active(list, *id).is_some()),
    );
    press_bind(presses.scenario, DISMISS_ALL);
    let list = wait_until(
        "every notification is dismissed by its bind",
        || notify_list(&mut agent, &session),
        |list| list["active"].as_array().is_some_and(Vec::is_empty),
    );
    for id in &piled {
        assert_eq!(
            closed_because(&list, *id).as_deref(),
            Some("dismissed"),
            "{id}: {list:#}"
        );
    }
    for summary in PILED {
        wait_until(
            &format!("notify-send of {summary} ends when it is dismissed"),
            || still_waiting(&mut agent, summary),
            |waiting| !waiting,
        );
    }
    press_bind(presses.scenario, TOGGLE_DND);
    wait_until(
        "do not disturb is off after its bind",
        || dnd(&mut agent, &session),
        |on| !*on,
    );

    power_off(&mut scenario, agent);
}

/// The connectors of the video card as the kernel has them: `(name, status)`,
/// the name without the card (`Virtual-1`).
fn connectors(agent: &mut Agent) -> Vec<(String, String)> {
    let listed = ask(
        agent,
        "for connector in /sys/class/drm/card*-*; do \
         name=${connector##*/}; echo \"${name#card*-} $(cat \"$connector/status\")\"; done",
    );
    listed
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(name, status)| (name.to_owned(), status.to_owned()))
        .collect()
}

/// Plugs a monitor into the connector or pulls it out. The kernel takes the
/// forced state without telling anybody, so the change event a real monitor
/// causes is sent after it: the compositor looks at the connectors again.
fn plug(agent: &mut Agent, connector: &str, plugged: bool) {
    let state = if plugged { "on" } else { "off" };
    ask(
        agent,
        &format!(
            "for status in /sys/class/drm/card*-{connector}/status; do echo {state} > \"$status\"; done; \
             udevadm trigger --action=change --subsystem-match=drm"
        ),
    );
}

/// The outputs `rachi wm state` lists as enabled, by name.
fn wm_outputs(agent: &mut Agent, session: &Session) -> BTreeSet<String> {
    let state = session_json(agent, session, "rachi wm state --json");
    state["outputs"]
        .as_array()
        .expect("the state has outputs")
        .iter()
        .filter(|output| output["enabled"] == true)
        .filter_map(|output| output["name"].as_str().map(str::to_owned))
        .collect()
}

/// Waits until our interface lists exactly the outputs the compositor draws
/// on, and those are `count`; returns them.
fn wait_for_outputs(agent: &mut Agent, session: &Session, count: usize) -> BTreeSet<String> {
    let (compositor, _) = wait_until(
        &format!("{count} outputs, the same from niri and from `rachi wm state`"),
        || {
            (
                compositor_outputs(agent, session),
                wm_outputs(agent, session),
            )
        },
        |(compositor, wm)| compositor.len() == count && compositor == wm,
    );
    compositor
}

fn assert_surfaces(
    agent: &mut Agent,
    session: &Session,
    kind: ShellKind,
    outputs: &BTreeSet<String>,
) {
    match kind {
        ShellKind::Rachi => wait_for_a_surface_on_each(agent, session, outputs),
        ShellKind::None => assert_no_shell_surface(agent, session),
    }
}

/// The height of the tile of every zone window, by its class.
fn zone_tiles(agent: &mut Agent, session: &Session) -> Vec<(String, f64)> {
    let windows = session_json(agent, session, "niri msg --json windows");
    let mut tiles: Vec<(String, f64)> = windows
        .as_array()
        .expect("niri answers with a list")
        .iter()
        .filter_map(|window| {
            let class = window["app_id"].as_str()?;
            let height = window["layout"]["tile_size"][1].as_f64()?;
            class
                .starts_with(ZONE_WINDOW)
                .then(|| (class.to_owned(), height))
        })
        .collect();
    tiles.sort_by(|one, other| one.0.cmp(&other.0));
    tiles
}

/// Whether every tile of `now` differs from its tile of `before` by `by`.
fn moved_by(now: &[(String, f64)], before: &[(String, f64)], by: f64) -> bool {
    now.len() == before.len()
        && now
            .iter()
            .zip(before)
            .all(|(new, old)| new.0 == old.0 && (new.1 - old.1 - by).abs() < 0.5)
}

/// The bar keeps its zone free on each of `outputs`: a window on each is
/// shorter by the zone while the shell runs than while it does not.
fn bar_keeps_its_zone(agent: &mut Agent, session: &Session, outputs: &BTreeSet<String>) {
    for (number, output) in outputs.iter().enumerate() {
        let class = format!("{ZONE_WINDOW}{number}");
        ask(
            agent,
            &format!(
                "{} niri msg action focus-monitor {output}",
                session.as_user()
            ),
        );
        ask(
            agent,
            &format!(
                "{} setsid alacritty --class {class} --title {class} </dev/null >/dev/null 2>&1 &",
                session.as_user()
            ),
        );
        wait_until(
            &format!("a window {class} on {output}"),
            || zone_tiles(agent, session),
            |tiles| tiles.len() == number + 1,
        );
    }
    // The windows settle at their size: the same a second apart.
    let (_, with_bar) = wait_until(
        "the windows at rest under the bar",
        || {
            let earlier = zone_tiles(agent, session);
            sleep(Duration::from_secs(1));
            (earlier, zone_tiles(agent, session))
        },
        |(earlier, later)| later.len() == outputs.len() && moved_by(later, earlier, 0.0),
    );
    println!("== tiles under the bar: {with_bar:?}");

    let (code, said) = user_manager(agent, session, &format!("stop {SHELL_UNIT}"));
    assert_eq!(code, Some(0), "the shell was not stopped: {said}");
    let without = wait_until(
        &format!("every window {BAR_ZONE} higher without the bar than {with_bar:?}"),
        || zone_tiles(agent, session),
        |tiles| moved_by(tiles, &with_bar, BAR_ZONE),
    );
    println!("== tiles without the bar: {without:?}");
    assert_eq!(
        surfaces_of(agent, session, BAR_NAMESPACE),
        Vec::<String>::new()
    );

    let (code, said) = user_manager(agent, session, &format!("start {SHELL_UNIT}"));
    assert_eq!(code, Some(0), "the shell was not started: {said}");
    wait_for_a_surface_on_each(agent, session, outputs);
    wait_until(
        &format!("every window back under the bar at {with_bar:?}"),
        || zone_tiles(agent, session),
        |tiles| moved_by(tiles, &with_bar, 0.0),
    );
}

/// Where the outputs are in the compositor's layout: left, top, width, height.
type Places = BTreeMap<String, (f64, f64, f64, f64)>;

fn places(agent: &mut Agent, session: &Session) -> Places {
    let outputs = session_json(agent, session, "niri msg --json outputs");
    let outputs = outputs.as_object().expect("niri answers with a map");
    outputs
        .iter()
        .filter_map(|(name, output)| {
            let logical = &output["logical"];
            let side = |key: &str| logical[key].as_f64();
            Some((
                name.clone(),
                (side("x")?, side("y")?, side("width")?, side("height")?),
            ))
        })
        .collect()
}

/// The part of the pointer's area, across and down, for a point of `output`.
/// The area is every output together.
fn part_of(places: &Places, output: &str, across: f64, down: f64) -> (f64, f64) {
    let edge = |pick: fn(&(f64, f64, f64, f64)) -> f64, least: bool| {
        let all = places.values().map(pick);
        if least {
            all.fold(f64::INFINITY, f64::min)
        } else {
            all.fold(f64::NEG_INFINITY, f64::max)
        }
    };
    let left = edge(|place| place.0, true);
    let top = edge(|place| place.1, true);
    let right = edge(|place| place.0 + place.2, false);
    let bottom = edge(|place| place.1 + place.3, false);
    let (x, y, _, _) = places[output];
    (
        (x + across - left) / (right - left),
        (y + down - top) / (bottom - top),
    )
}

/// What the scenario of the island presses with, and where.
struct Presses<'machine> {
    scenario: &'machine mut Scenario,
    places: Places,
    /// The outputs whose end island is not on the bar: the central island holds its sections there.
    central: BTreeSet<String>,
    /// How far down its output the bar of the shell really is, found by [`find_the_bar`]: another layer
    /// surface that keeps a zone at the top edge moves it. 0 until it is found.
    down: BTreeMap<String, f64>,
}

impl Presses<'_> {
    fn at(&mut self, output: &str, across: f64, down: f64) {
        let (x, y) = part_of(&self.places, output, across, down);
        println!("== a press on {output} at {across},{down}: {x:.4},{y:.4} of the pointer's area");
        self.scenario
            .vm
            .click_at(x, y)
            .expect("the pointer is clicked");
        sleep(Duration::from_millis(300));
    }

    /// On the island of the bar the scenario opens on `output`.
    fn island(&mut self, output: &str) {
        let width = self.places[output].2;
        let down = self.bar_down(output) + ISLAND_MIDDLE;
        if self.central.contains(output) {
            self.at(output, width / 2.0, down);
        } else {
            self.at(output, width - END_ISLAND, down);
        }
    }

    fn bar_down(&self, output: &str) -> f64 {
        self.down.get(output).copied().unwrap_or(0.0)
    }

    /// Inside the open island, on its header: no control is there.
    fn inside(&mut self, output: &str) {
        let width = self.places[output].2;
        let down = self.bar_down(output) + INSIDE_ISLAND;
        if self.central.contains(output) {
            self.at(output, width / 2.0, down);
        } else {
            self.at(output, width - INSIDE_END_ISLAND, down);
        }
    }

    /// On the window of the output, away from the island: a quarter in, three quarters down.
    fn window(&mut self, output: &str) {
        let (_, _, width, height) = self.places[output];
        self.at(output, width / 4.0, height * 0.75);
    }

    fn escape(&mut self) {
        self.scenario.vm.press(&["esc"]).expect("Escape is pressed");
    }
}

fn islands(agent: &mut Agent, session: &Session) -> Vec<String> {
    surfaces_of(agent, session, ISLAND_NAMESPACE)
}

/// The islands after they were left alone for [`ISLAND_SETTLES`].
fn islands_later(agent: &mut Agent, session: &Session) -> Vec<String> {
    sleep(ISLAND_SETTLES);
    islands(agent, session)
}

/// What the shell wrote to the journal about its islands, its sections and
/// its sources, or the end of what it wrote when it said nothing of them.
fn shell_said(agent: &mut Agent) -> String {
    let journal = format!("journalctl -b --no-pager -o cat _SYSTEMD_USER_UNIT={SHELL_UNIT}");
    let script = format!(
        "{journal} | grep -iE 'island|section|left out|error|warn' | tail -n 40 | grep . \
         || {journal} | tail -n 40"
    );
    shell(agent, &script, LIMIT).1
}

/// Waits for `seen` in the open islands; when it does not come, prints what
/// the shell said and panics with `what` and the islands last seen.
fn wait_for_the_islands(
    agent: &mut Agent,
    session: &Session,
    what: &str,
    seen: impl Fn(&Vec<String>) -> bool,
) -> Vec<String> {
    let started = Instant::now();
    loop {
        let found = islands(agent, session);
        if seen(&found) {
            return found;
        }
        if started.elapsed() >= LIMIT {
            println!("== the shell said:\n{}", shell_said(agent));
            panic!("{what}: not within {LIMIT:?}; last seen: {found:?}");
        }
        sleep(Duration::from_millis(500));
    }
}

fn wait_for_islands(agent: &mut Agent, session: &Session, what: &str, expected: &[&str]) {
    wait_for_the_islands(
        agent,
        session,
        &format!("{what}: islands on {expected:?}"),
        |found| found == expected,
    );
}

/// The output and the window the compositor has in focus, as it names them.
fn focus(agent: &mut Agent, session: &Session) -> (String, String) {
    let output = session_json(agent, session, "niri msg --json focused-output");
    let window = session_json(agent, session, "niri msg --json focused-window");
    let named = |value: &Value, key: &str| value[key].as_str().unwrap_or("none").to_owned();
    (
        named(&output, "name"),
        format!("{} {}", window["id"], named(&window, "app_id")),
    )
}

/// Proves where a press lands before anything relies on it: a press on the
/// window of an output gives that output the focus. The other output goes
/// first, so the focus has to move at least once. A press that lands
/// elsewhere fails here, with the point it used and where the focus is.
fn presses_land_where_they_are_aimed(
    agent: &mut Agent,
    session: &Session,
    presses: &mut Presses,
    outputs: &[&str],
) {
    println!("== focus before any press: {:?}", focus(agent, session));
    for output in outputs.iter().rev() {
        presses.window(output);
        let (focused, window) = wait_until(
            &format!(
                "a press on the window of {output} gives that output the focus (the pointer's \
                 area is taken to be every output together: {:?})",
                presses.places
            ),
            || focus(agent, session),
            |(focused, _)| focused == output,
        );
        println!("== a press on the window of {output}: focus on {focused}, window {window}");
    }
}

/// How many presses the shell says reached the bar of `output` (its line `island: a press on the bar of`).
fn bar_presses(agent: &mut Agent, output: &str) -> usize {
    let script = format!(
        "journalctl -b --no-pager -o cat _SYSTEMD_USER_UNIT={SHELL_UNIT} \
         | grep -c 'island: a press on the bar of {output}$'; true"
    );
    shell(agent, &script, LIMIT).1.trim().parse().unwrap_or(0)
}

/// The layer surfaces of `output` that are not the shell's, as `namespace on layer`.
fn foreign_layers(agent: &mut Agent, session: &Session, output: &str) -> Vec<String> {
    let layers = session_json(agent, session, "niri msg --json layers");
    layers
        .as_array()
        .into_iter()
        .flatten()
        .filter(|layer| layer["output"] == output)
        .filter(|layer| {
            !layer["namespace"]
                .as_str()
                .is_some_and(|namespace| namespace.starts_with("rachi-"))
        })
        .map(|layer| format!("{} on {}", layer["namespace"], layer["layer"]))
        .collect()
}

/// Finds how far down `output` the bar of the shell is, from the shell's own word: the pointer presses the
/// middle of the output's width step by step from its top until the shell says a press reached its bar.
/// The place is not taken from the theme alone, because the compositor decides it: a layer surface of
/// another program that keeps a zone at the top edge (a second bar) pushes ours down, and a press where the
/// bar should have been lands on that program. What else is on the output is printed first.
///
/// The press that is found may have opened the central island; the same press again closes it. Leaves no
/// island open and the offset in `presses.down`.
fn find_the_bar(agent: &mut Agent, session: &Session, presses: &mut Presses, output: &str) {
    let foreign = foreign_layers(agent, session, output);
    if foreign.is_empty() {
        println!("== no layer surface of another program on {output}");
    } else if FOREIGN_BAR_IS_KNOWN {
        println!(
            "== KNOWN GAP: {output} has layer surfaces of other programs beside the shell: {foreign:?} \
             (FOREIGN_BAR_IS_KNOWN). The bar is looked for where it is."
        );
    } else {
        panic!(
            "{output} has layer surfaces of other programs in a session of the shell: {foreign:?}"
        );
    }
    let width = presses.places[output].2;
    let before = bar_presses(agent, output);
    let mut found = None;
    let mut down = BAR_SEARCH_STEP / 2.0;
    while found.is_none() && down < BAR_SEARCH_DEPTH {
        presses.at(output, width / 2.0, down);
        if bar_presses(agent, output) > before {
            found = Some(down);
        } else {
            down += BAR_SEARCH_STEP;
        }
    }
    let Some(hit) = found else {
        println!("== the shell said:\n{}", shell_said(agent));
        where_the_presses_go(agent, session, presses, output);
        panic!(
            "no press in the top {BAR_SEARCH_DEPTH} px of {output} reached the bar of the shell; \
             what was found out is printed above"
        );
    };
    // The first press that arrives is in the top `BAR_SEARCH_STEP` px of the bar or of its island, which
    // begins `ISLAND_MIDDLE - ISLAND_HALF` below the bar's top: the middle of the island is then within
    // a step of this.
    let top = (hit - BAR_SEARCH_STEP / 2.0).max(0.0);
    println!(
        "== the bar of {output} is {top} px down its output (the first press to reach it was at {hit})"
    );
    presses.down.insert(output.to_owned(), top);
    if islands(agent, session).iter().any(|on| on == output) {
        presses.at(output, width / 2.0, hit);
        wait_for_islands(
            agent,
            session,
            "the press that found the bar, pressed again",
            &[],
        );
    }
}

/// Presses the island the scenario uses on `output` unless one is open there, and waits for it.
fn open_island(agent: &mut Agent, session: &Session, presses: &mut Presses, output: &str) {
    if islands(agent, session).is_empty() {
        presses.island(output);
    }
    wait_for_islands(agent, session, "a press on the island", &[output]);
}

/// Finds which island of `output` the scenario can open: the end island, or
/// the central one when the end island has nothing to show and is not on the
/// bar (D-007). Leaves that island open; none is open on `output` before.
fn find_island(agent: &mut Agent, session: &Session, presses: &mut Presses, output: &str) {
    let opened = |found: &Vec<String>| found.iter().any(|on| on == output);
    presses.island(output);
    let started = Instant::now();
    while started.elapsed() < END_ISLAND_OPENS {
        if opened(&islands(agent, session)) {
            println!("== the end island of {output} opens the controls");
            return;
        }
        sleep(Duration::from_millis(500));
    }
    println!(
        "== no island on {output} after a press on its end island; the shell said:\n{}",
        shell_said(agent)
    );
    println!("== the central island of {output} is pressed: it opens with a section of its own");
    presses.central.insert(output.to_owned());
    presses.island(output);
    let started = Instant::now();
    while started.elapsed() < CENTRAL_ISLAND_OPENS {
        if opened(&islands(agent, session)) {
            return;
        }
        sleep(Duration::from_millis(500));
    }
    println!("== the shell said:\n{}", shell_said(agent));
    where_the_presses_go(agent, session, presses, output);
    panic!(
        "a press on the central island of {output} opened no island within \
         {CENTRAL_ISLAND_OPENS:?}; what was found out is printed above (`== press probe`, \
         `== the bar with its protocol`)"
    );
}

/// The lines of `log` in the guest that say what the pointer did: the events
/// of `wl_pointer` as the client got them, and what `also` matches.
fn pointer_lines(agent: &mut Agent, source: &str, also: &str) -> String {
    let script = format!("{source} | grep -E 'wl_pointer[#@][0-9]+\\.|{also}' | tail -n 80; true");
    shell(agent, &script, LIMIT).1
}

/// Run when a press on the bar opened nothing, before the scenario fails: it
/// finds out how far a press of the machine's pointer gets, and prints it.
/// Nothing is asserted here.
///
/// 1. What the image has, and every layer surface the compositor knows:
///    something above the bar would be listed.
/// 2. The press probe (`apps/rachi-shell/tests/press-probe-layer.qml`): a
///    strip of its own Quickshell on the layer of the bar, pressed twice on
///    `output`, the pointer coming from elsewhere and then at rest on it. Its
///    log has the events of `wl_pointer` it was sent (`WAYLAND_DEBUG`) and a
///    line for each thing its items saw.
/// 3. The bar itself, started again with `WAYLAND_DEBUG`, pressed twice on
///    its central island: the events of `wl_pointer` in its journal beside
///    its own lines of a press.
/// 4. A picture of the output, as the compositor draws it.
fn where_the_presses_go(agent: &mut Agent, session: &Session, presses: &mut Presses, output: &str) {
    let versions =
        "pacman -Q niri quickshell qt6-base qt6-declarative qt6-wayland libinput 2>&1; true";
    println!(
        "== press probe: the image has\n{}",
        shell(agent, versions, LIMIT).1
    );
    let layers = in_session(agent, session, "niri msg --json layers", LIMIT).1;
    println!("== press probe: every layer surface\n{layers}");

    // The probe: a layer surface of another Quickshell, on the layer of the bar.
    ask(agent, &format!("mkdir -p {PRESS_PROBE_DIRECTORY}"));
    let probe = format!("{PRESS_PROBE_DIRECTORY}/{PRESS_PROBE_FILE}");
    agent
        .write_file(&probe, PRESS_PROBE.as_bytes(), 0o644)
        .expect("the press probe is laid into the guest");
    ask(
        agent,
        &format!(
            "{} WAYLAND_DEBUG=client QS_DISABLE_CRASH_HANDLER=1 setsid quickshell --no-color \
             -p {probe} </dev/null >{PRESS_PROBE_LOG} 2>&1 &",
            session.as_user()
        ),
    );
    let started = Instant::now();
    let mut shown = false;
    while !shown && started.elapsed() < END_ISLAND_OPENS * 3 {
        sleep(Duration::from_millis(500));
        shown = surfaces_of(agent, session, PRESS_PROBE_NAMESPACE)
            .iter()
            .any(|on| on == output);
    }
    println!("== press probe: its strip is on {output}: {shown}");
    if shown {
        sleep(Duration::from_secs(1));
        let (_, _, width, height) = presses.places[output];
        // From the bar to the strip, then once more with the pointer at rest on it.
        presses.at(output, width / 2.0, height - PRESS_PROBE_MIDDLE);
        sleep(Duration::from_secs(1));
        presses.at(output, width / 2.0, height - PRESS_PROBE_MIDDLE);
        sleep(Duration::from_secs(1));
    }
    println!(
        "== press probe: what the strip was sent and what its items saw (two presses)\n{}",
        pointer_lines(
            agent,
            &format!("cat {PRESS_PROBE_LOG}"),
            "PRESS-PROBE|WARN|ERROR"
        )
    );
    shell(
        agent,
        &format!("pkill -u {SESSION_USER} -f {probe}; sleep 1"),
        LIMIT,
    );

    // The bar itself, with the protocol it is spoken to in its journal.
    let (_, set) = user_manager(agent, session, "set-environment WAYLAND_DEBUG=client");
    let (_, again) = user_manager(agent, session, &format!("restart {SHELL_UNIT}"));
    println!("== the bar with its protocol: started again ({set}{again})");
    let started = Instant::now();
    let mut bars = Vec::new();
    while !bars.iter().any(|on| on == output) && started.elapsed() < END_ISLAND_OPENS * 3 {
        sleep(Duration::from_millis(500));
        bars = surfaces_of(agent, session, BAR_NAMESPACE);
    }
    println!("== the bar with its protocol: bars on {bars:?}");
    // The journal takes a limited number of lines in a while: the start of the shell is let pass.
    sleep(JOURNAL_RESTS);
    presses.window(output);
    sleep(Duration::from_secs(1));
    presses.island(output);
    sleep(Duration::from_secs(1));
    presses.island(output);
    sleep(Duration::from_secs(1));
    let journal = format!(
        "journalctl -b --no-pager -o cat _SYSTEMD_USER_UNIT={SHELL_UNIT} --since=-{}s",
        JOURNAL_RESTS.as_secs() / 2
    );
    println!(
        "== the bar with its protocol: what the shell was sent and what it said (a press on \
         the window, two on the central island)\n{}",
        pointer_lines(agent, &journal, "island: |Suppressed")
    );
    println!("== islands after that: {:?}", islands(agent, session));
    user_manager(agent, session, "unset-environment WAYLAND_DEBUG");

    let (code, taken) = in_session(
        agent,
        session,
        &format!("niri msg action screenshot-screen --path {PRESS_PROBE_PICTURE}"),
        LIMIT,
    );
    sleep(Duration::from_secs(2));
    match agent.read_file(PRESS_PROBE_PICTURE) {
        Ok(picture) => {
            let file = std::env::var_os("VMTEST_SCREENSHOT_DIR")
                .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
                .join("island-not-opened.png");
            let saved = std::fs::write(&file, &picture);
            println!(
                "screenshot: {} ({} bytes, {saved:?})",
                file.display(),
                picture.len()
            );
        }
        Err(error) => println!("== no picture of the output ({code:?}, {taken}): {error:?}"),
    }
}

/// What an island that was never pressed inside does on Escape and on a
/// press on a window: printed for the reader of the run, nothing is asserted.
fn island_before_a_press_inside(
    agent: &mut Agent,
    session: &Session,
    presses: &mut Presses,
    output: &str,
) {
    let said = |left: &[String]| {
        if left.is_empty() {
            "closes it"
        } else {
            "leaves it open"
        }
    };
    open_island(agent, session, presses, output);
    presses.escape();
    let escape = said(&islands_later(agent, session));
    open_island(agent, session, presses, output);
    presses.window(output);
    let window = said(&islands_later(agent, session));
    println!("== island before a press inside: Escape {escape}, a press on a window {window}");
}

/// The island of D-007 on niri, on the two outputs with a window each that
/// [`bar_keeps_its_zone`] left: the end island and its section "controls".
fn island_opens_in_its_place(
    scenario: &mut Scenario,
    agent: &mut Agent,
    session: &Session,
    outputs: &BTreeSet<String>,
) {
    let [first, second] = &outputs.iter().map(String::as_str).collect::<Vec<_>>()[..] else {
        panic!("the island is checked on two outputs: {outputs:?}");
    };
    let tiles = zone_tiles(agent, session);
    assert_eq!(tiles.len(), 2, "a window on each output: {tiles:?}");

    let mut presses = Presses {
        places: places(agent, session),
        scenario,
        central: BTreeSet::new(),
        down: BTreeMap::new(),
    };
    println!("== outputs in the layout: {:?}", presses.places);
    presses_land_where_they_are_aimed(agent, session, &mut presses, &[first, second]);
    assert_eq!(islands(agent, session), Vec::<String>::new());
    // Where the bar of each output really is, before anything on it is pressed.
    find_the_bar(agent, session, &mut presses, first);
    find_the_bar(agent, session, &mut presses, second);

    // A press opens the island on its output, over the windows: no tile moves.
    find_island(agent, session, &mut presses, first);
    wait_for_islands(agent, session, "the first press", &[first]);
    sleep(ISLAND_SETTLES);
    let under = zone_tiles(agent, session);
    assert!(
        moved_by(&under, &tiles, 0.0),
        "the tiles moved under an open island: {under:?}, before {tiles:?}"
    );

    island_before_a_press_inside(agent, session, &mut presses, first);

    // A press inside keeps it; Escape then closes it.
    open_island(agent, session, &mut presses, first);
    presses.inside(first);
    assert_eq!(
        islands_later(agent, session),
        [*first],
        "a press inside closed the island"
    );
    presses.escape();
    wait_for_islands(agent, session, "Escape after a press inside", &[]);

    // A press on a window closes one that was pressed inside.
    open_island(agent, session, &mut presses, first);
    presses.inside(first);
    assert_eq!(islands_later(agent, session), [*first]);
    presses.window(first);
    wait_for_islands(
        agent,
        session,
        "a press on a window after a press inside",
        &[],
    );

    // One island per output: the other output opens its own, and no output has two.
    open_island(agent, session, &mut presses, first);
    find_island(agent, session, &mut presses, second);
    let open = islands(agent, session);
    println!("== islands after a press on the other output: {open:?}");
    let distinct: BTreeSet<&String> = open.iter().collect();
    assert_eq!(
        distinct.len(),
        open.len(),
        "an output has two islands: {open:?}"
    );
    let still = zone_tiles(agent, session);
    assert!(
        moved_by(&still, &tiles, 0.0),
        "the tiles moved: {still:?}, before {tiles:?}"
    );

    // The rest of the scenario starts from a bar at rest: the shell is started again by what follows.
}

#[vmtest(shell = [rachi, none])]
fn two_outputs_are_listed_by_wm_outputs(kind: ShellKind) {
    let name = format!("shell_{kind}_two_outputs_are_listed_by_wm_outputs");
    let (mut scenario, mut agent) = live_machine_of(&name, |spec| {
        spec.accelerated_3d = true;
        spec.outputs = 2;
        spec.disk_gb = 1;
    });
    let built = required_path("VMTEST_PROGRAMS");
    for program in WM_PROGRAMS {
        put(
            &mut agent,
            &built.join(program),
            &format!("{PROGRAM_DIRECTORY}/{program}"),
            0o755,
        );
    }
    let session = wait_for_session(&mut agent);

    // The card has two connectors and a monitor on the first.
    let found = connectors(&mut agent);
    println!("== connectors: {found:?}");
    let [(first, first_status), (second, second_status)] = &found[..] else {
        panic!("the video card does not have two connectors: {found:?}");
    };
    assert_eq!(
        (first_status.as_str(), second_status.as_str()),
        ("connected", "disconnected"),
        "the connectors do not start as one monitor on the first: {found:?}"
    );

    if let Some(module) = kind.module() {
        enable_shell(&mut agent, &session, module);
    }
    start_wmd(&mut agent, &session);
    let one = wait_for_outputs(&mut agent, &session, 1);
    assert_eq!(one, BTreeSet::from([first.clone()]));
    assert_surfaces(&mut agent, &session, kind, &one);

    // A second monitor is plugged in while everything runs.
    plug(&mut agent, second, true);
    let two = wait_for_outputs(&mut agent, &session, 2);
    assert_eq!(two, BTreeSet::from([first.clone(), second.clone()]));
    let (_, state) = user_json(&mut agent, &session, "rachi wm state --json");
    let positions: BTreeSet<String> = state["outputs"]
        .as_array()
        .expect("the state has outputs")
        .iter()
        .map(|output| output["position"].to_string())
        .collect();
    assert_eq!(positions.len(), 2, "the two outputs are at one place");
    assert_surfaces(&mut agent, &session, kind, &two);

    if kind == ShellKind::Rachi {
        bar_keeps_its_zone(&mut agent, &session, &two);
        island_opens_in_its_place(&mut scenario, &mut agent, &session, &two);
        // A shell started with two outputs there finds both, as one started with one did.
        kill_and_wait(&mut agent, &session, SHELL_UNIT, "quickshell");
        assert_surfaces(&mut agent, &session, kind, &two);
    }

    // And pulled out again.
    plug(&mut agent, second, false);
    let left = wait_for_outputs(&mut agent, &session, 1);
    assert_eq!(left, one);
    assert_surfaces(&mut agent, &session, kind, &one);

    power_off(&mut scenario, agent);
}
