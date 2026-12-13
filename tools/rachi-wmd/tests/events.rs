//! `wm.event` gives the state first and the events of the compositor after
//! it, to every subscriber; the requests act on the compositor and refuse
//! with code 6 what it lacks. All over a real socket on the compositor in
//! memory.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rachi_agent::ExitCode;
use rachi_caps::wm;
use rachi_ipc::client::{Client, ClientError};
use rachi_ipc::server::{Options, Server, Stopper};
use rachi_wm::{Caps, Compositor, MemCompositor, WmEvent};
use rachi_wmd::service::Wmd;
use rachi_wmd::topics::{self, WmState};
use serde_json::json;
use tempfile::TempDir;

const SOON: Duration = Duration::from_secs(5);

struct Running {
    _directory: TempDir,
    path: PathBuf,
    stopper: Stopper,
    serving: Option<JoinHandle<()>>,
}

impl Running {
    fn start(mem: &Arc<MemCompositor>, options: Options) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("rachi").join("wm.sock");
        let wmd = Wmd::shared(Arc::clone(mem) as Arc<dyn Compositor>);
        let server = Server::bind(&path, Arc::new(wmd.clone()), options).unwrap();
        wmd.publish_through(&server.publisher()).unwrap();
        let stopper = server.stopper();
        let serving = Some(thread::spawn(move || server.run()));
        Self {
            _directory: directory,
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

fn next_wm_event(client: &mut Client) -> WmEvent {
    let message = client.next_event(Some(SOON)).unwrap().expect("an event");
    assert_eq!(message.topic, topics::EVENT);
    serde_json::from_value(message.data).unwrap()
}

#[test]
fn wmd_subscribe_state_then_events() {
    let mem = Arc::new(MemCompositor::new());
    let first = mem.spawn_window("alacritty", "shell");
    let running = Running::start(&mem, Options::default());
    let mut client = running.client();

    let subscribed = client.subscribe(&[topics::EVENT]).unwrap();
    let state: WmState = serde_json::from_value(subscribed.state[topics::EVENT].clone()).unwrap();
    assert_eq!(state, WmState::of(mem.as_ref()).unwrap());
    assert_eq!(state.windows.len(), 1);
    assert_eq!(state.windows[0].id, first);

    let second = mem.spawn_window("firefox", "web");
    match next_wm_event(&mut client) {
        WmEvent::WindowOpened { window } => assert_eq!(window.id, second),
        other => panic!("not the opening of the window: {other:?}"),
    }
    client
        .request(topics::FOCUS, json!({"target": "window", "id": first.0}))
        .unwrap();
    loop {
        match next_wm_event(&mut client) {
            WmEvent::WindowFocused { id: Some(id) } if id == first => break,
            _ => {}
        }
    }
}

#[test]
fn two_subscribers_hear_every_event_and_the_late_one_gets_the_state() {
    let mem = Arc::new(MemCompositor::new());
    let running = Running::start(&mem, Options::default());
    let (mut one, mut two) = (running.client(), running.client());
    one.subscribe(&[topics::EVENT]).unwrap();
    two.subscribe(&[topics::EVENT]).unwrap();

    let opened = mem.spawn_window("alacritty", "shell");
    for client in [&mut one, &mut two] {
        assert!(matches!(
            next_wm_event(client),
            WmEvent::WindowOpened { window } if window.id == opened
        ));
    }
    let mut late = running.client();
    let state = late.subscribe(&[topics::EVENT]).unwrap().state;
    assert!(state[topics::EVENT].to_string().contains("alacritty"));
}

#[test]
fn a_slow_subscriber_is_closed_with_slow_consumer_and_the_others_go_on() {
    const QUEUE: usize = 8;
    let mem = Arc::new(MemCompositor::new());
    let running = Running::start(
        &mem,
        Options {
            queue: QUEUE,
            ..Options::default()
        },
    );
    let mut slow = running.client();
    let mut quick = running.client();
    slow.subscribe(&[topics::EVENT]).unwrap();
    quick.subscribe(&[topics::EVENT]).unwrap();

    let title = "x".repeat(32 * 1024);
    let spawner = {
        let mem = Arc::clone(&mem);
        thread::spawn(move || {
            for _ in 0..300 {
                mem.spawn_window("bulk", &title);
            }
        })
    };
    let mut heard = 0;
    while heard < 300 {
        next_wm_event(&mut quick);
        heard += 1;
    }
    spawner.join().unwrap();

    let end = loop {
        match slow.next_event(Some(SOON)) {
            Ok(Some(_)) => {}
            Ok(None) => panic!("neither an event nor the end"),
            Err(end) => break end,
        }
    };
    let ClientError::Refused(body) = end else {
        panic!("closed without the reason: {end:?}");
    };
    assert_eq!(body.id, "ipc.slow_consumer");
    assert_eq!(body.details["queue"], QUEUE);
}

#[test]
fn window_action_and_apply_layout_reach_the_compositor() {
    let mem = Arc::new(MemCompositor::new());
    let window = mem.spawn_window("alacritty", "shell");
    let running = Running::start(&mem, Options::default());
    let mut client = running.client();

    client
        .request(
            topics::WINDOW_ACTION,
            json!({"window": window.0, "action": "float"}),
        )
        .unwrap();
    assert!(mem.windows().unwrap()[0].state.floating);

    let workspace = mem.workspaces().unwrap()[0].id;
    client
        .request(
            topics::APPLY_LAYOUT,
            json!({"workspace": workspace.0, "mode": "tiling"}),
        )
        .unwrap();
    assert!(mem.layout_of(workspace).is_some());

    let unknown = client
        .request(
            topics::WINDOW_ACTION,
            json!({"window": 9999, "action": "close"}),
        )
        .unwrap_err();
    assert!(matches!(unknown, ClientError::Refused(_)));
    let malformed = client
        .request(topics::FOCUS, json!({"target": "nowhere"}))
        .unwrap_err();
    let ClientError::Refused(body) = malformed else {
        panic!("not refused");
    };
    assert_eq!(body.code, ExitCode::InvalidInput);
}

#[test]
fn wmd_unsupported_action_is_code_6() {
    let mem = Arc::new(MemCompositor::with_caps(Caps::of(&[wm::LAYOUT_FLOATING])));
    let window = mem.spawn_window("alacritty", "shell");
    let running = Running::start(&mem, Options::default());
    let mut client = running.client();

    let refused = client
        .request(
            topics::WINDOW_ACTION,
            json!({"window": window.0, "action": "fullscreen"}),
        )
        .unwrap_err();
    let ClientError::Refused(body) = refused else {
        panic!("not refused: {refused:?}");
    };
    assert_eq!(body.code, ExitCode::Unsupported);
    assert_eq!(body.id, "module.unsupported");
}
