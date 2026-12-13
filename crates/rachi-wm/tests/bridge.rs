//! `BridgeCompositor` against a fake bridge on a socket pair; no niri, no host socket.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread::{self, JoinHandle};

use rachi_agent::ExitCode;
use rachi_wm::bridge::BridgeCompositor;
use rachi_wm::bridge::protocol::{Method, Request};
use rachi_wm::{
    Compositor, FocusTarget, LayoutMode, LayoutOpts, MemCompositor, SessionOpts, WindowAction,
    WindowId, WorkspaceId,
};
use serde_json::{Value, json};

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
        BridgeCompositor::over(Box::new(reader), Box::new(client)),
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
        Box::new(client),
    );
    assert!(silent.workspaces().is_err());
}

#[test]
fn everything_but_the_reads_is_code_6_and_never_a_panic() {
    let (compositor, bridge) = fake_bridge(|_| Vec::new());
    let refusals = [
        compositor.events().err(),
        compositor.focus(FocusTarget::Window(WindowId(1))).err(),
        compositor
            .window_action(WindowId(1), WindowAction::Close)
            .err(),
        compositor
            .apply_layout(WorkspaceId(1), LayoutMode::Tiling, &LayoutOpts::default())
            .err(),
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
fn a_program_that_is_not_there_is_an_error() {
    let error = BridgeCompositor::spawn(Path::new("/nonexistent/rachi-niri-bridge"));
    assert!(error.is_err());
}
