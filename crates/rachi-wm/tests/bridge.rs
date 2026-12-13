//! `BridgeCompositor` against a fake bridge on a socket pair; no niri, no host socket.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread::{self, JoinHandle};

use rachi_agent::ExitCode;
use rachi_caps::wm;
use rachi_wm::bridge::BridgeCompositor;
use rachi_wm::bridge::protocol::{Method, Request, event_line};
use rachi_wm::{
    Compositor, FocusTarget, KeymapConfig, LayoutMode, LayoutOpts, MemCompositor, OutputSetting,
    OutputsConfig, SessionOpts, WindowAction, WindowId, WmEvent, WorkspaceId,
};
use serde_json::{Value, json};

/// The writing end of a socket pair: dropping it closes the writing side, which
/// the reader thread's clone of the socket would otherwise keep open.
struct Writer(UnixStream);

impl Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        let _ = self.0.shutdown(std::net::Shutdown::Write);
    }
}

/// A bridge that answers each line with `answer(request)`; returns what was asked.
fn fake_bridge(
    answer: impl Fn(&Request) -> Vec<String> + Send + 'static,
) -> (BridgeCompositor, JoinHandle<Vec<Method>>) {
    let (client, server) = UnixStream::pair().unwrap();
    let handle = thread::spawn(move || {
        let mut asked = Vec::new();
        let mut writer = server.try_clone().unwrap();
        for line in BufReader::new(server).lines() {
            let request: Request = serde_json::from_str(&line.unwrap()).unwrap();
            asked.push(request.method);
            for reply in answer(&request) {
                writeln!(writer, "{reply}").unwrap();
            }
        }
        asked
    });
    let reader = BufReader::new(client.try_clone().unwrap());
    (
        BridgeCompositor::over(Box::new(reader), Box::new(Writer(client))),
        handle,
    )
}

fn reply(request: &Request, result: Value) -> String {
    json!({"id": request.id, "result": result}).to_string()
}

#[test]
fn reads_come_back_as_the_model() {
    let mem = MemCompositor::new();
    let workspaces = serde_json::to_value(mem.workspaces().unwrap()).unwrap();
    let outputs = serde_json::to_value(mem.outputs().unwrap()).unwrap();
    let (compositor, bridge) = fake_bridge(move |request| {
        let result = match request.method {
            Method::Version => json!("26.04"),
            Method::Workspaces => workspaces.clone(),
            Method::Windows => json!([]),
            Method::Outputs => outputs.clone(),
            _ => json!(null),
        };
        vec![reply(request, result)]
    });
    assert_eq!(compositor.version().unwrap(), "26.04");
    assert_eq!(compositor.workspaces().unwrap(), mem.workspaces().unwrap());
    assert!(compositor.windows().unwrap().is_empty());
    assert_eq!(compositor.outputs().unwrap(), mem.outputs().unwrap());
    drop(compositor);
    assert_eq!(
        bridge.join().unwrap(),
        [
            Method::Version,
            Method::Workspaces,
            Method::Windows,
            Method::Outputs
        ]
    );
}

#[test]
fn pushed_events_before_a_reply_are_skipped() {
    let (compositor, bridge) = fake_bridge(|request| {
        vec![
            json!({"event": {"kind": "reserved"}}).to_string(),
            reply(request, json!("26.04")),
        ]
    });
    assert_eq!(compositor.version().unwrap(), "26.04");
    drop(compositor);
    bridge.join().unwrap();
}

#[test]
fn an_error_of_the_bridge_keeps_its_id_and_code() {
    let (compositor, bridge) = fake_bridge(|request| {
        vec![
            json!({"id": request.id, "error": {
                "code": 6, "id": "module.unsupported", "message": "no", "details": {"module": "wm.niri"}
            }})
            .to_string(),
        ]
    });
    let error = compositor.windows().unwrap_err();
    assert_eq!(error.id(), "module.unsupported");
    assert_eq!(error.code(), ExitCode::Unsupported);
    drop(compositor);
    bridge.join().unwrap();
}

#[test]
fn a_reply_to_another_question_is_an_error() {
    let (compositor, bridge) = fake_bridge(|_| vec![json!({"id": 99, "result": []}).to_string()]);
    assert!(compositor.windows().is_err());
    drop(compositor);
    bridge.join().unwrap();
}

#[test]
fn a_garbled_or_missing_reply_is_an_error_not_a_panic() {
    let (compositor, bridge) = fake_bridge(|_| vec!["not json".to_owned()]);
    assert!(compositor.outputs().is_err());
    drop(compositor);
    bridge.join().unwrap();

    let (client, server) = UnixStream::pair().unwrap();
    drop(server);
    let silent = BridgeCompositor::over(
        Box::new(BufReader::new(client.try_clone().unwrap())),
        Box::new(Writer(client)),
    );
    assert!(silent.workspaces().is_err());
}

#[test]
fn what_niri_cannot_do_is_code_6_and_never_a_panic() {
    let (compositor, bridge) = fake_bridge(|_| Vec::new());
    let refusals = [
        compositor
            .apply_layout(WorkspaceId(1), LayoutMode::Tiling, &LayoutOpts::default())
            .err(),
        compositor.set_keymap(&KeymapConfig::default()).err(),
        compositor.reload().err(),
        compositor.save_session().err(),
        compositor.start_session(&SessionOpts::default()).err(),
    ];
    for refusal in refusals {
        let error = refusal.expect("refused");
        assert_eq!(error.id(), "module.unsupported");
        assert_eq!(error.code(), ExitCode::Unsupported);
    }
    assert_eq!(compositor.module(), "wm.niri");
    drop(compositor);
    assert!(bridge.join().unwrap().is_empty(), "nothing was asked");
}

#[test]
fn niri_does_not_declare_always_on_top() {
    let (compositor, bridge) = fake_bridge(|_| Vec::new());
    let caps = compositor.caps();
    assert!(caps.has(wm::WINDOW_ACTIONS));
    assert!(caps.has(wm::OUTPUTS_CONFIG));
    for missing in [wm::ALWAYS_ON_TOP, wm::PIP, wm::SCRATCHPAD, wm::KEYMAP] {
        assert!(!caps.has(missing), "{missing}");
    }
    for action in [
        WindowAction::AlwaysOnTop,
        WindowAction::Pip,
        WindowAction::Scratchpad,
    ] {
        let error = compositor.window_action(WindowId(1), action).unwrap_err();
        assert_eq!(error.code(), ExitCode::Unsupported);
    }
    drop(compositor);
    assert!(bridge.join().unwrap().is_empty(), "refused before asking");
}

/// Replies `true` and keeps the params of what it was asked.
type Seen = std::sync::Arc<std::sync::Mutex<Vec<Value>>>;

fn recording_bridge() -> (BridgeCompositor, JoinHandle<Vec<Method>>, Seen) {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let keep = seen.clone();
    let (compositor, bridge) = fake_bridge(move |request| {
        keep.lock()
            .unwrap()
            .push(Value::Object(request.params.clone()));
        vec![reply(request, json!(true))]
    });
    (compositor, bridge, seen)
}

#[test]
fn focus_and_window_action_round_trip_with_their_params() {
    let (compositor, bridge, seen) = recording_bridge();
    compositor.focus(FocusTarget::Window(WindowId(3))).unwrap();
    compositor
        .focus(FocusTarget::Output("DP-1".into()))
        .unwrap();
    compositor
        .window_action(
            WindowId(3),
            WindowAction::MoveToWorkspace {
                workspace: WorkspaceId(2),
            },
        )
        .unwrap();
    compositor
        .window_action(WindowId(3), WindowAction::Close)
        .unwrap();
    compositor
        .set_outputs(&OutputsConfig {
            outputs: vec![OutputSetting {
                name: "DP-1".into(),
                scale: Some(2.0),
                ..OutputSetting::default()
            }],
        })
        .unwrap();
    drop(compositor);
    assert_eq!(
        bridge.join().unwrap(),
        [
            Method::Focus,
            Method::Focus,
            Method::WindowAction,
            Method::WindowAction,
            Method::SetOutputs
        ]
    );
    let params = seen.lock().unwrap().clone();
    assert_eq!(params[0], json!({"target": "window", "id": 3}));
    assert_eq!(params[1], json!({"target": "output", "id": "DP-1"}));
    assert_eq!(
        params[2],
        json!({"window": 3, "action": "move_to_workspace", "workspace": 2})
    );
    assert_eq!(params[3], json!({"window": 3, "action": "close"}));
    assert_eq!(params[4]["outputs"][0]["scale"], json!(2.0));
}

#[test]
fn a_refusal_of_niri_reaches_the_caller_with_its_words() {
    let (compositor, bridge) = fake_bridge(|request| {
        vec![
            json!({"id": request.id, "error": {
                "code": 1, "id": "internal.error", "message": "niri refused: no such window",
                "details": {}
            }})
            .to_string(),
        ]
    });
    let error = compositor
        .window_action(WindowId(99), WindowAction::Close)
        .unwrap_err();
    assert_eq!(error.id(), "internal.error");
    assert!(error.to_string().contains("no such window"), "{error}");
    drop(compositor);
    bridge.join().unwrap();
}

#[test]
fn a_program_that_is_not_there_is_an_error() {
    let error = BridgeCompositor::spawn(Path::new("/nonexistent/rachi-niri-bridge"));
    assert!(error.is_err());
}

#[test]
fn bridge_events_reach_client() {
    let mem = MemCompositor::new();
    let id = mem.spawn_window("app", "title");
    let window = mem
        .windows()
        .unwrap()
        .into_iter()
        .find(|each| each.id == id)
        .unwrap();
    let opened = WmEvent::WindowOpened { window };
    let closed = WmEvent::WindowClosed { id: WindowId(9) };
    let lines = [event_line(&opened), event_line(&closed)];
    let (compositor, bridge) = fake_bridge(move |request| match request.method {
        Method::Subscribe => {
            let mut out = vec![
                reply(request, json!(true)),
                // a line that is neither a reply nor an event the model knows
                json!({"event": {"kind": "reserved"}}).to_string(),
            ];
            out.extend(lines.clone());
            out
        }
        _ => vec![reply(request, json!("26.04"))],
    });
    let mut stream = compositor.events().unwrap();
    assert_eq!(stream.next().unwrap().unwrap(), opened);
    assert_eq!(stream.next().unwrap().unwrap(), closed);
    assert_eq!(
        compositor.version().unwrap(),
        "26.04",
        "reads share the child"
    );
    drop(compositor);
    bridge.join().unwrap();
    assert!(stream.next().is_none(), "the stream ends with the bridge");
}

fn write_script(directory: &Path, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = directory.join("fake-bridge.sh");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn client_restarts_bridge() {
    let directory = tempfile::tempdir().unwrap();
    // Each start counts itself, answers one question and exits.
    let program = write_script(
        directory.path(),
        &format!(
            "echo x >> {runs}\nn=$(wc -l < {runs})\nread line\nprintf '{{\"id\":1,\"result\":\"run-%s\"}}\\n' \"$n\"",
            runs = directory.path().join("runs").display()
        ),
    );
    let compositor = BridgeCompositor::spawn(&program).unwrap();
    assert_eq!(compositor.version().unwrap(), "run-1");
    assert_eq!(
        compositor.version().unwrap(),
        "run-2",
        "restarted on the next call"
    );
    assert_eq!(compositor.version().unwrap(), "run-3");
}
