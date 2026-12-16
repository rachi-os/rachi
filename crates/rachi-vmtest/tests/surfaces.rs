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

use std::collections::BTreeSet;
use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::{Agent, ShellKind, vmtest};
use serde_json::Value;

use common::files::put;
use common::plugins::{
    PROGRAM_DIRECTORY, install_and_enable, package, start_wmd, unit_of, user_json,
};
use common::session::{
    SESSION_USER, SHELL_UNIT, Session, enable_shell, user_manager, wait_for_session,
};
use common::{ask, live_machine_of, power_off, required_path, shell};

const LIMIT: Duration = Duration::from_secs(60);
/// The namespace of the layer surfaces of `apps/rachi-shell/shell.qml`.
const SHELL_NAMESPACE: &str = "rachi-shell";
/// The namespace of a bar (`Rachi.Shell.Surfaces`, `BarSurface`).
const BAR_NAMESPACE: &str = "rachi-bar";
/// The zone the default bar keeps free: `islands` of size `m`, 32 px and the margin of 8 (D-006).
const BAR_ZONE: f64 = 40.0;
/// The class of the windows the zone of the bar is measured on, before the number of the output.
const ZONE_WINDOW: &str = "rachi-bar-zone-";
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
        ShellKind::None => assert_no_shell_surface(&mut agent, &session),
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

    assert_eq!(compositor_outputs(&mut agent, &session), outputs);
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
