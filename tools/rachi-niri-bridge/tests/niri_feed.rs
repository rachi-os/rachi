//! The event feed against a throwaway niri that drops the stream; never the host's niri.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::thread;
use std::time::Duration;

use rachi_niri_bridge::{NiriSocket, feed};
use rachi_wm::WmEvent;

fn window(id: u64) -> String {
    format!(
        r#"{{"id":{id},"title":"t","app_id":"a","pid":null,"workspace_id":null,"is_focused":false,
        "is_floating":false,"is_urgent":false,"layout":{{"pos_in_scrolling_layout":null,
        "tile_size":[1.0,1.0],"window_size":[1,1],"tile_pos_in_workspace_view":null,
        "window_offset_in_tile":[0.0,0.0]}},"focus_timestamp":null}}"#
    )
    .replace('\n', "")
}

/// Accepts one stream and sends the whole state it is told, then drops it.
fn one_stream(listener: &UnixListener, windows: &[u64]) {
    let (stream, _) = listener.accept().unwrap();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let mut stream = reader.into_inner();
    writeln!(stream, r#"{{"Ok":"Handled"}}"#).unwrap();
    let all: Vec<String> = windows.iter().map(|id| window(*id)).collect();
    writeln!(
        stream,
        r#"{{"WindowsChanged":{{"windows":[{}]}}}}"#,
        all.join(",")
    )
    .unwrap();
}

#[test]
fn event_stream_reconnects() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let niri = thread::spawn(move || {
        one_stream(&listener, &[1, 2]);
        one_stream(&listener, &[2, 3]);
    });
    let mut told = Vec::new();
    feed::run(
        &NiriSocket::at(&path),
        Duration::from_millis(10),
        || {},
        |event| {
            told.push(event);
            // Stop after the closing of 1 and the opening of 3, which only the second stream can say.
            let closed = told
                .iter()
                .any(|each| matches!(each, WmEvent::WindowClosed { .. }));
            let opened = told
                .iter()
                .filter(|each| matches!(each, WmEvent::WindowOpened { .. }))
                .count();
            !(closed && opened == 3)
        },
    );
    niri.join().unwrap();
    let ids: Vec<String> = told
        .iter()
        .filter_map(|each| match each {
            WmEvent::WindowOpened { window } => Some(format!("opened {}", window.id.0)),
            WmEvent::WindowClosed { id } => Some(format!("closed {}", id.0)),
            _ => None,
        })
        .collect();
    assert_eq!(ids, ["opened 1", "opened 2", "closed 1", "opened 3"]);
}
