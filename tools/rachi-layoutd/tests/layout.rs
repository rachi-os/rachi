//! The daemon on the compositor in memory, over a real socket in a temporary
//! directory: modes, the floating of a new window, the journal, the positions
//! kept across a restart.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rachi_agent::ids;
use rachi_ipc::client::{Client, ClientError};
use rachi_ipc::server::{Options, Server, Stopper};
use rachi_layoutd::persistence::{self, load_into};
use rachi_layoutd::service::Layoutd;
use rachi_layoutd::topics::{self, ActionData, JournalLine, WorkspaceMode};
use rachi_wm::layout::{DEFAULT_MODE, State, on_event};
use rachi_wm::{
    Caps, Compositor, LayoutMode, MemCompositor, Point, Rect, Window, WindowId, WmEvent,
    WorkspaceId,
};
use rachi_wm_runtime::relay::Timing;
use serde_json::json;
use tempfile::TempDir;

const SOON: Duration = Duration::from_secs(5);
const MAIN: WorkspaceId = WorkspaceId(1);

struct Running {
    directory: TempDir,
    path: PathBuf,
    stopper: Stopper,
    serving: Option<JoinHandle<()>>,
}

impl Running {
    fn start(mem: &Arc<MemCompositor>) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("rachi").join("layout.sock");
        let state = Arc::new(Mutex::new(State::new(DEFAULT_MODE)));
        let daemon = Layoutd::new(Arc::clone(mem) as Arc<dyn Compositor>, state);
        let server = Server::bind(&path, Arc::new(daemon.clone()), Options::default()).unwrap();
        daemon
            .run_through(&server.publisher(), Timing::default())
            .unwrap();
        let stopper = server.stopper();
        let serving = Some(thread::spawn(move || server.run()));
        Self {
            directory,
            path,
            stopper,
            serving,
        }
    }

    fn client(&self) -> Client {
        Client::connect(&self.path).unwrap()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stopper.stop();
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}

fn set(client: &mut Client, workspace: WorkspaceId, mode: LayoutMode) {
    client
        .request(topics::SET, json!({"workspace": workspace.0, "mode": mode}))
        .unwrap();
}

fn waits_for(what: &str, mut condition: impl FnMut() -> bool) {
    let until = Instant::now() + SOON;
    while !condition() {
        assert!(Instant::now() < until, "timed out: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn floating(mem: &MemCompositor, window: WindowId) -> bool {
    mem.windows()
        .unwrap()
        .iter()
        .find(|candidate| candidate.id == window)
        .is_some_and(|found| found.state.floating)
}

#[test]
fn layout_set_floating_floats_a_new_window() {
    let mem = Arc::new(MemCompositor::new());
    let running = Running::start(&mem);
    let mut client = running.client();

    let before = mem.spawn_window("alacritty", "before");
    thread::sleep(Duration::from_millis(100));
    assert!(!floating(&mem, before), "the default mode leaves windows");

    set(&mut client, MAIN, LayoutMode::Floating);
    let after = mem.spawn_window("alacritty", "after");
    waits_for("the new window floats", || floating(&mem, after));
    waits_for("the old window floats with the switch", || {
        floating(&mem, before)
    });
}

#[test]
fn layout_mode_event_gives_the_state_first_then_each_change() {
    let mem = Arc::new(MemCompositor::new());
    let running = Running::start(&mem);
    let mut client = running.client();

    let subscribed = client.subscribe(&[topics::MODE]).unwrap();
    let state: Vec<WorkspaceMode> =
        serde_json::from_value(subscribed.state[topics::MODE].clone()).unwrap();
    assert_eq!(state.len(), 2);
    assert!(state.iter().all(|row| row.mode == DEFAULT_MODE));

    let mut other = running.client();
    set(&mut other, MAIN, LayoutMode::Floating);
    let event = client.next_event(Some(SOON)).unwrap().expect("an event");
    assert_eq!(event.topic, topics::MODE);
    let change: WorkspaceMode = serde_json::from_value(event.data).unwrap();
    assert_eq!(
        change,
        WorkspaceMode {
            workspace: MAIN,
            mode: LayoutMode::Floating
        }
    );
}

#[test]
fn get_and_list_answer_the_modes_and_refuse_an_unknown_workspace() {
    let mem = Arc::new(MemCompositor::new());
    let running = Running::start(&mem);
    let mut client = running.client();
    set(&mut client, MAIN, LayoutMode::Floating);

    let got: WorkspaceMode = serde_json::from_value(
        client
            .request(topics::GET, json!({"workspace": MAIN.0}))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(got.mode, LayoutMode::Floating);
    let listed: Vec<WorkspaceMode> =
        serde_json::from_value(client.request(topics::LIST, json!({})).unwrap()).unwrap();
    assert_eq!(listed.len(), 2);

    let refused = client
        .request(topics::SET, json!({"workspace": 99, "mode": "floating"}))
        .unwrap_err();
    assert!(matches!(&refused, ClientError::Refused(error) if error.id == ids::INPUT_INVALID.id));
}

#[test]
fn tiling_is_code_6_only_without_window_actions() {
    let bare = Arc::new(MemCompositor::with_caps(Caps::of(&[])));
    let running = Running::start(&bare);
    let mut client = running.client();
    let refused = client
        .request(topics::SET, json!({"workspace": MAIN.0, "mode": "tiling"}))
        .unwrap_err();
    assert!(
        matches!(&refused, ClientError::Refused(error) if error.id == ids::MODULE_UNSUPPORTED.id)
    );
    let mem = Arc::new(MemCompositor::new());
    let capable = Running::start(&mem);
    let answer = capable
        .client()
        .request(topics::SET, json!({"workspace": MAIN.0, "mode": "tiling"}))
        .unwrap();
    assert_eq!(answer["mode"], "tiling");
}

#[test]
fn the_journal_over_ipc_names_the_event_and_the_reason() {
    let mem = Arc::new(MemCompositor::new());
    let running = Running::start(&mem);
    let mut client = running.client();
    set(&mut client, MAIN, LayoutMode::Floating);
    let window = mem.spawn_window("alacritty", "shell");
    waits_for("the window floats", || floating(&mem, window));

    let lines: Vec<JournalLine> =
        serde_json::from_value(client.request(topics::JOURNAL, json!({"last": 1})).unwrap())
            .unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].event, "window-opened");
    assert!(matches!(lines[0].action, ActionData::MoveFloating { window: id, .. } if id == window));
    assert!(lines[0].reason.contains("cascade"), "{}", lines[0].reason);
    let ActionData::MoveFloating { x, y, .. } = lines[0].action else {
        panic!("a move was journaled");
    };
    waits_for("the window is where the model put it", || {
        mem.windows().unwrap().iter().any(|listed| {
            listed.id == window && listed.geometry.map(|rect| (rect.x, rect.y)) == Some((x, y))
        })
    });
    let all: Vec<JournalLine> =
        serde_json::from_value(client.request(topics::JOURNAL, json!({})).unwrap()).unwrap();
    assert_eq!(all.len(), 2);
    assert!(matches!(
        all[0].action,
        ActionData::SetFloating { floating: true, .. }
    ));
}

fn moved(app_id: &str, x: i32, y: i32) -> WmEvent {
    let mut window = Window {
        id: WindowId(7),
        app_id: Some(app_id.to_owned()),
        title: None,
        workspace: Some(MAIN),
        output: None,
        geometry: Some(Rect {
            x,
            y,
            width: 100,
            height: 100,
        }),
        state: Default::default(),
        pid: None,
    };
    window.state.floating = true;
    WmEvent::WindowMoved { window }
}

#[test]
fn layoutd_restart_keeps_positions() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("state").join("layout-positions.json");
    let first = Arc::new(Mutex::new(State::new(DEFAULT_MODE)));
    on_event(&mut first.lock().unwrap(), moved("foot", 120, 80));
    assert!(persistence::save_if_changed(
        &first,
        &path,
        &mut rachi_host::RealHost
    ));
    assert!(
        !persistence::save_if_changed(&first, &path, &mut rachi_host::RealHost),
        "nothing changed since the write"
    );

    let second = load_into(State::new(DEFAULT_MODE), &path, |warning| {
        panic!("{warning}")
    });
    let expected: BTreeMap<String, Point> = [("foot".to_owned(), Point { x: 120, y: 80 })].into();
    assert_eq!(second.remembered(), &expected);
}

#[test]
fn layoutd_restart_starts_from_the_default_modes() {
    let mem = Arc::new(MemCompositor::new());
    {
        let running = Running::start(&mem);
        set(&mut running.client(), MAIN, LayoutMode::Floating);
    }
    let restarted = Running::start(&mem);
    let got: WorkspaceMode = serde_json::from_value(
        restarted
            .client()
            .request(topics::GET, json!({"workspace": MAIN.0}))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(got.mode, DEFAULT_MODE, "modes are not written to disk");
    let _ = &restarted.directory;
}
