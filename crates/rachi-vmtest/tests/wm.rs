//! The window manager contract on the real niri: the live image's session of
//! the `live` user, with the cases of `rachi_wm::contract` run against it
//! through `rachi-niri-bridge` by `rachi-wm-contract`.
//!
//! Needs a test image, QEMU and OVMF, and the two test-only programs built
//! from the working copy (`VMTEST_PROGRAMS`), so the scenario is ignored by
//! default; `scripts/vmtest-live.sh` runs it.
//!
//! `layout_modes` is the second scenario: `rachi-wmd` and its `rachi-layoutd`
//! on the same session, three workspaces in the three layout modes.

mod common;

use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::Agent;
use serde_json::Value;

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

/// The start of a command that runs as the session user, with the session's
/// environment.
fn as_session_user(session: &Session) -> String {
    format!(
        "sudo -u {SESSION_USER} env XDG_RUNTIME_DIR={runtime} NIRI_SOCKET={socket} \
         WAYLAND_DISPLAY={display} RACHI_NIRI_BRIDGE={PROGRAM_DIRECTORY}/rachi-niri-bridge",
        runtime = session.runtime_dir,
        socket = session.niri_socket,
        display = session.wayland_display,
    )
}

/// Runs a command as the session user, with the session's environment.
fn in_session(
    agent: &mut Agent,
    session: &Session,
    command: &str,
    limit: Duration,
) -> (Option<i32>, String) {
    let script = format!("{} {command} 2>&1", as_session_user(session));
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

const LAYOUT_PROGRAMS: [&str; 3] = ["rachi", "rachi-wmd", "rachi-layoutd"];
/// Where the scenario gives `rachi-wmd` a system of its own: the live image
/// has no module lists, and a daemon refuses to start without an enabled `wm.*`.
const MODULE_ROOT: &str = "/tmp/rachi-wm-root";
const WINDOW_CLASS_PREFIX: &str = "rachi-lm-";
const WINDOWS_PER_WORKSPACE: usize = 3;
const WINDOW_LIMIT: Duration = Duration::from_secs(30);
const COMMAND_LIMIT: Duration = Duration::from_secs(30);
/// `DEFAULT_MASTER_RATIO` of `rachi-wm`: no `layouts.toml` is written here.
const MASTER_RATIO: f64 = 0.6;
/// Share of the output's logical width by which the master tile may differ
/// from the ratio: niri's gaps (16 px by default, three of them across the
/// view), the borders and the rounding of proportions to pixels take up to
/// about 5 % of a 1280 px output; this leaves room, a wrong ratio (the 0.5 of
/// scrolling, or a full width) is still caught.
const WIDTH_TOLERANCE: f64 = 0.08;
/// Pixels: niri reports sizes and positions in whole pixels of the logical space.
const PIXEL_SLACK: f64 = 2.0;
/// Time for the layout daemon to act on the last window before it is read.
const SETTLE: Duration = Duration::from_secs(4);

#[derive(Clone, Copy)]
enum Mode {
    Floating,
    Tiling,
    Scrolling,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Floating => "floating",
            Self::Tiling => "tiling",
            Self::Scrolling => "scrolling",
        }
    }
}

/// The logical space of an output as niri reports it: with the transform and
/// the scale already applied, so a rotated output has its sides swapped here.
struct Space {
    width: f64,
    height: f64,
    transform: String,
}

/// The tile of one test window, in the logical space of its output.
struct Tile {
    id: u64,
    floating: bool,
    column: Option<u64>,
    size: (f64, f64),
    position: Option<(f64, f64)>,
}

fn pair(value: &Value) -> Option<(f64, f64)> {
    Some((value.get(0)?.as_f64()?, value.get(1)?.as_f64()?))
}

/// Runs a niri command of the session and parses its JSON, or `None` while
/// it does not answer in JSON yet.
fn niri_json(agent: &mut Agent, session: &Session, command: &str) -> Option<Value> {
    let script = format!(
        "{} niri msg --json {command} 2>/dev/null",
        as_session_user(session)
    );
    let (_, output) = shell(agent, &script, COMMAND_LIMIT);
    serde_json::from_str(&output).ok()
}

/// The first output of niri; `rachi` and the windows live in its space.
fn first_output(agent: &mut Agent, session: &Session) -> Space {
    let outputs = niri_json(agent, session, "outputs").expect("niri lists its outputs");
    let output = outputs
        .as_object()
        .and_then(|map| map.values().next())
        .expect("niri has an output");
    let logical = output
        .get("logical")
        .expect("the output has a logical size");
    Space {
        width: logical["width"].as_f64().expect("a logical width"),
        height: logical["height"].as_f64().expect("a logical height"),
        transform: output["logical"]["transform"]
            .as_str()
            .or_else(|| output["transform"].as_str())
            .unwrap_or("Normal")
            .to_owned(),
    }
}

/// The test windows of one workspace, in the order niri lists them.
fn tiles_of(agent: &mut Agent, session: &Session, workspace: u64) -> Vec<Tile> {
    let Some(Value::Array(windows)) = niri_json(agent, session, "windows") else {
        return Vec::new();
    };
    windows
        .iter()
        .filter(|window| {
            window["workspace_id"].as_u64() == Some(workspace)
                && window["app_id"]
                    .as_str()
                    .is_some_and(|class| class.starts_with(WINDOW_CLASS_PREFIX))
        })
        .map(|window| {
            let layout = &window["layout"];
            Tile {
                id: window["id"].as_u64().expect("a window id"),
                floating: window["is_floating"].as_bool().unwrap_or(false),
                column: layout["pos_in_scrolling_layout"][0].as_u64(),
                size: pair(&layout["tile_size"]).expect("a tile size"),
                position: pair(&layout["tile_pos_in_workspace_view"]),
            }
        })
        .collect()
}

/// Opens one alacritty window on the focused workspace and waits until niri
/// lists it there.
fn open_window(agent: &mut Agent, session: &Session, workspace: u64, class: &str, already: usize) {
    let command = format!(
        "{} setsid alacritty --class {class} --title {class} </dev/null >/dev/null 2>&1 &",
        as_session_user(session)
    );
    ask(agent, &command);
    let started = Instant::now();
    while tiles_of(agent, session, workspace).len() <= already {
        assert!(
            started.elapsed() < WINDOW_LIMIT,
            "alacritty {class} did not open on workspace {workspace} within {WINDOW_LIMIT:?}"
        );
        sleep(Duration::from_secs(1));
    }
}

/// The id of the workspace niri has focused.
fn focused_workspace(agent: &mut Agent, session: &Session) -> u64 {
    let workspaces = niri_json(agent, session, "workspaces").expect("niri lists workspaces");
    workspaces
        .as_array()
        .and_then(|list| list.iter().find(|row| row["is_focused"] == true))
        .and_then(|row| row["id"].as_u64())
        .expect("a focused workspace")
}

/// Starts `rachi-wmd` (which starts `rachi-layoutd`) in the session and waits
/// until `rachi layout list` is answered.
fn start_wmd(agent: &mut Agent, session: &Session) {
    put(
        agent,
        &required_path("VMTEST_PROGRAMS").join("rachi-niri-bridge"),
        &format!("{PROGRAM_DIRECTORY}/rachi-niri-bridge"),
        0o755,
    );
    ask(
        agent,
        &format!(
            "mkdir -p {MODULE_ROOT}/etc/rachi {MODULE_ROOT}/usr/share/rachi/modules/wm && \
             printf 'schema = 1\\nenabled = [\"wm.niri\"]\\n' > {MODULE_ROOT}/etc/rachi/modules.toml && \
             printf 'id = \"niri\"\\nkind = \"wm\"\\ncontract = 1\\ncaps = [\"wm.window_actions\", \"wm.outputs_config\"]\\n' \\
               > {MODULE_ROOT}/usr/share/rachi/modules/wm/niri.toml && \
             chmod -R a+rX {MODULE_ROOT}"
        ),
    );
    ask(
        agent,
        &format!(
            "{} RACHI_LAYOUTD={PROGRAM_DIRECTORY}/rachi-layoutd setsid \
             {PROGRAM_DIRECTORY}/rachi-wmd --root {MODULE_ROOT} </dev/null >/tmp/rachi-wmd.log 2>&1 &",
            as_session_user(session)
        ),
    );
    let started = Instant::now();
    loop {
        let (code, listing) = in_session(
            agent,
            session,
            &format!("{PROGRAM_DIRECTORY}/rachi layout list"),
            COMMAND_LIMIT,
        );
        if code == Some(0) {
            println!("== rachi layout list\n{listing}");
            return;
        }
        assert!(
            started.elapsed() < SESSION_LIMIT,
            "rachi-layoutd did not answer within {SESSION_LIMIT:?}:\n{listing}\n{}",
            ask(agent, "tail -n 30 /tmp/rachi-wmd.log")
        );
        sleep(Duration::from_secs(2));
    }
}

/// Takes the picture with the compositor (QEMU cannot dump a 3D card) and
/// saves it as evidence; no golden to compare with until the owner approves.
fn save_screenshot(agent: &mut Agent, session: &Session, mode: Mode) {
    let guest_file = format!("/tmp/layout_modes_{}.png", mode.name());
    let (_, taken) = in_session(
        agent,
        session,
        &format!("niri msg action screenshot-screen --path {guest_file}"),
        COMMAND_LIMIT,
    );
    let started = Instant::now();
    while ask(agent, &format!("test -s {guest_file} && echo ready; true")) != "ready" {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the screenshot {guest_file} was not made:\n{taken}"
        );
        sleep(Duration::from_secs(1));
    }
    let picture = agent
        .read_file(&guest_file)
        .expect("the screenshot is read");
    let directory =
        std::env::var_os("VMTEST_SCREENSHOT_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let file = directory.join(format!("layout_modes_{}.png", mode.name()));
    std::fs::write(&file, &picture).expect("the screenshot is saved");
    println!("screenshot: {} ({} bytes)", file.display(), picture.len());
}

fn assert_inside(space: &Space, tiles: &[Tile]) {
    for tile in tiles {
        let Some((left, top)) = tile.position else {
            continue;
        };
        assert!(
            left >= -PIXEL_SLACK
                && top >= -PIXEL_SLACK
                && left + tile.size.0 <= space.width + PIXEL_SLACK
                && top + tile.size.1 <= space.height + PIXEL_SLACK,
            "window {} at ({left}, {top}) of {:?} is not inside the output {}x{} (transform {})",
            tile.id,
            tile.size,
            space.width,
            space.height,
            space.transform
        );
    }
}

fn assert_floating(tiles: &[Tile]) {
    for tile in tiles {
        assert!(
            tile.floating,
            "window {} is not floating in floating mode",
            tile.id
        );
    }
}

/// Tiling: the master column of `master_ratio`, one stack column with the
/// rest, everything inside the output.
fn assert_tiling(space: &Space, tiles: &[Tile]) {
    assert!(
        tiles.iter().all(|tile| !tile.floating),
        "a window floats in tiling mode"
    );
    let mut columns: Vec<u64> = tiles.iter().filter_map(|tile| tile.column).collect();
    columns.sort_unstable();
    columns.dedup();
    assert_eq!(
        columns.len(),
        2,
        "tiling has a master and one stack column, got {columns:?}"
    );
    let master: Vec<&Tile> = tiles
        .iter()
        .filter(|tile| tile.column == columns.first().copied())
        .collect();
    assert_eq!(master.len(), 1, "the master column holds one window");
    assert_eq!(
        tiles
            .iter()
            .filter(|tile| tile.column == columns.get(1).copied())
            .count(),
        tiles.len() - 1,
        "the stack column holds the other windows"
    );
    let share = master[0].size.0 / space.width;
    assert!(
        (share - MASTER_RATIO).abs() <= WIDTH_TOLERANCE,
        "the master takes {share:.3} of the {} px wide output (transform {}), wanted {MASTER_RATIO} +- {WIDTH_TOLERANCE}",
        space.width,
        space.transform
    );
    assert_inside(space, tiles);
}

/// Scrolling is niri's own: nothing floats, a column per window, and the
/// widths are the ones niri gave, equal and not the master's.
fn assert_scrolling(tiles: &[Tile]) {
    assert!(
        tiles.iter().all(|tile| !tile.floating),
        "a window floats in scrolling mode"
    );
    let mut columns: Vec<u64> = tiles.iter().filter_map(|tile| tile.column).collect();
    columns.sort_unstable();
    columns.dedup();
    assert_eq!(
        columns.len(),
        tiles.len(),
        "scrolling gives every window a column"
    );
    let first = tiles[0].size.0;
    for tile in tiles {
        assert!(
            (tile.size.0 - first).abs() <= PIXEL_SLACK,
            "window {} is {} px wide, the first {first}: rachi changed a width in scrolling",
            tile.id,
            tile.size.0
        );
    }
}

#[test]
#[ignore = "needs a test image, QEMU, OVMF and the programs of the working copy: scripts/vmtest-live.sh runs it"]
fn layout_modes() {
    let (mut scenario, mut agent) = live_machine_of("layout_modes", |spec| {
        spec.accelerated_3d = true;
        spec.disk_gb = 1;
    });
    let built: PathBuf = required_path("VMTEST_PROGRAMS");
    for program in LAYOUT_PROGRAMS {
        put(
            &mut agent,
            &built.join(program),
            &format!("{PROGRAM_DIRECTORY}/{program}"),
            0o755,
        );
    }
    let session = wait_for_session(&mut agent);
    start_wmd(&mut agent, &session);
    let space = first_output(&mut agent, &session);
    println!(
        "output {}x{} logical, transform {}",
        space.width, space.height, space.transform
    );

    for (position, mode) in [Mode::Floating, Mode::Tiling, Mode::Scrolling]
        .into_iter()
        .enumerate()
    {
        in_session(
            &mut agent,
            &session,
            &format!("niri msg action focus-workspace {}", position + 1),
            COMMAND_LIMIT,
        );
        let workspace = focused_workspace(&mut agent, &session);
        let (code, said) = in_session(
            &mut agent,
            &session,
            &format!(
                "{PROGRAM_DIRECTORY}/rachi layout set {} --workspace {workspace}",
                mode.name()
            ),
            COMMAND_LIMIT,
        );
        assert_eq!(
            code,
            Some(0),
            "rachi layout set {} failed:\n{said}",
            mode.name()
        );
        for number in 0..WINDOWS_PER_WORKSPACE {
            let class = format!("{WINDOW_CLASS_PREFIX}{}-{number}", mode.name());
            open_window(&mut agent, &session, workspace, &class, number);
        }
        sleep(SETTLE);
        let tiles = tiles_of(&mut agent, &session, workspace);
        assert_eq!(
            tiles.len(),
            WINDOWS_PER_WORKSPACE,
            "{} windows",
            mode.name()
        );
        for tile in &tiles {
            println!(
                "{}: window {} floating={} column={:?} size={:?} position={:?}",
                mode.name(),
                tile.id,
                tile.floating,
                tile.column,
                tile.size,
                tile.position
            );
        }
        save_screenshot(&mut agent, &session, mode);
        match mode {
            Mode::Floating => assert_floating(&tiles),
            Mode::Tiling => assert_tiling(&space, &tiles),
            Mode::Scrolling => assert_scrolling(&tiles),
        }
    }

    power_off(&mut scenario, agent);
}
