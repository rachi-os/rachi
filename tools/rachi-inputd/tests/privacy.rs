//! 19.2, the negative privacy test: a corpus of marker key sequences goes through the daemon, and
//! no marker is found in its journal, its ipc state and events, the files it wrote or its stdio.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rachi_input_core::DeviceId;
use rachi_inputd::device::{NoKeyboard, SourceEvent};
use rachi_inputd::engine::Engine;
use rachi_inputd::layout_topic::{LAYOUT, LayoutService};
use rachi_inputd::settings::Settings;
use rachi_ipc::client::Client;
use rachi_ipc::server::{Options, Server};
use rachi_paths::SystemPaths;

#[path = "common/fakes.rs"]
mod fakes;
use fakes::{Recorder, ScriptedSource, added, alt_shift, key};

/// Codes no ordinary key has, each rendered as a decimal and a hex string the test looks for.
const MARKER_SEQUENCES: [[u16; 4]; 3] = [
    [61001, 61002, 61003, 61004],
    [0xBEEF, 0xCAFE, 0xF00D, 0xFACE],
    [47001, 47002, 47003, 47004],
];

const RULES: &str =
    "[[keyboard]]\nmatch = { vendor = \"046d\", product = \"c52b\" }\nlayouts = [\"us\", \"ru\"]\n";

fn markers() -> Vec<String> {
    MARKER_SEQUENCES
        .iter()
        .flatten()
        .flat_map(|code| [format!("{code}"), format!("{code:x}"), format!("{code:X}")])
        .collect()
}

fn corpus() -> Vec<SourceEvent> {
    let mut events = vec![added(1, 0x046d, 0xc52b)];
    for sequence in MARKER_SEQUENCES {
        for code in sequence {
            events.push(key(1, code, 1));
            events.push(key(1, code, 2));
            events.push(key(1, code, 0));
        }
        events.extend(alt_shift(1));
    }
    events.push(SourceEvent::Removed(DeviceId(1)));
    events
}

fn files_under(directory: &Path, found: &mut String) {
    for entry in fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        found.push_str(&path.display().to_string());
        if path.is_dir() {
            files_under(&path, found);
        } else {
            found.push_str(&fs::read_to_string(&path).unwrap_or_default());
        }
    }
}

fn assert_no_marker(place: &str, text: &str) {
    for marker in markers() {
        assert!(!text.contains(&marker), "marker {marker} found in {place}");
    }
}

#[test]
fn privacy_no_marker_in_logs_state_or_stdio() {
    let root = tempfile::tempdir().unwrap();
    let settings = Arc::new(Settings::load(SystemPaths::new(root.path())).unwrap());
    settings.replace_config(RULES).unwrap();
    settings.set_consent(true).unwrap();

    let recorder = Arc::new(Recorder::default());
    let layout = LayoutService::default();
    let socket = root.path().join("input.sock");
    let server = Server::bind(&socket, Arc::new(layout.clone()), Options::default()).unwrap();
    layout.publish_through(&server.publisher());
    let stopper = server.stopper();
    let serving = std::thread::spawn(move || server.run());
    let mut client = Client::connect(&socket).unwrap();
    let subscribed = client.subscribe(&[LAYOUT]).unwrap();
    let mut ipc = format!("{subscribed:?}");

    let events = corpus();
    let debug_of_events = format!("{events:?}");
    Engine::new(
        ScriptedSource::new(events),
        NoKeyboard,
        Arc::clone(&settings),
        Arc::new(Tee {
            recorder: recorder.clone(),
            service: layout,
        }),
        recorder.clone(),
    )
    .run();
    while let Some(message) = client.next_event(Some(Duration::from_millis(300))).unwrap() {
        ipc.push_str(&format!("{message:?}"));
    }
    stopper.stop();
    serving.join().unwrap();

    assert!(ipc.contains("ru"), "the test saw no layout event: {ipc}");
    assert_no_marker("the debug text of the events", &debug_of_events);
    assert_no_marker("the journal", &recorder.lines.lock().unwrap().join("\n"));
    assert_no_marker("the layouts", &recorder.layouts.lock().unwrap().join("\n"));
    assert_no_marker("the ipc state and events", &ipc);
    let mut written = String::new();
    files_under(root.path(), &mut written);
    assert_no_marker("the files", &written);
}

#[test]
fn the_library_prints_nothing() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in fs::read_dir(source).unwrap().flatten() {
        if entry.file_name() == "main.rs" {
            continue;
        }
        let text = fs::read_to_string(entry.path()).unwrap();
        for printer in [
            "println!",
            "eprintln!",
            "print!",
            "dbg!",
            "stdout()",
            "stderr()",
        ] {
            assert!(
                !text.contains(printer),
                "{} uses {printer}",
                entry.path().display()
            );
        }
    }
}

struct Tee {
    recorder: Arc<Recorder>,
    service: LayoutService,
}

impl rachi_inputd::engine::LayoutSink for Tee {
    fn layout_changed(&self, layout: &str) {
        self.recorder.layout_changed(layout);
        self.service.layout_changed(layout);
    }
}
