//! The `wm.*` topics are the return types of the compositor trait, and a
//! daemon on the compositor in memory answers every one over a real socket.

use std::sync::Arc;
use std::thread;

use rachi_ipc::client::Client;
use rachi_ipc::server::{Options, Server};
use rachi_wm::{Compositor, MemCompositor, Result};
use rachi_wmd::service::Wmd;
use rachi_wmd::topics::{self, WmCaps};
use schemars::JsonSchema;
use serde_json::{Value, json};

fn schema_of_return<Payload: JsonSchema>(
    _read: impl Fn(&dyn Compositor) -> Result<Payload>,
) -> Value {
    rachi_agent::output_schema::<Payload>()
}

#[test]
fn wm_topics_fields_match_trait() {
    let schemas = topics::schemas();
    assert_eq!(
        schemas[topics::WORKSPACES],
        schema_of_return(|compositor| compositor.workspaces())
    );
    assert_eq!(
        schemas[topics::WINDOWS],
        schema_of_return(|compositor| compositor.windows())
    );
    assert_eq!(
        schemas[topics::OUTPUTS],
        schema_of_return(|compositor| compositor.outputs())
    );
}

#[test]
fn the_schemas_of_the_wm_topics_are_stable() {
    insta::assert_json_snapshot!(topics::schemas());
}

#[test]
fn the_daemon_on_mem_answers_every_topic_over_a_socket() {
    let mem = MemCompositor::new();
    let window = mem.spawn_window("alacritty", "shell");
    let expected_caps = mem.caps();
    let expected_workspaces = serde_json::to_value(mem.workspaces().unwrap()).unwrap();
    let expected_windows = serde_json::to_value(mem.windows().unwrap()).unwrap();
    let expected_outputs = serde_json::to_value(mem.outputs().unwrap()).unwrap();
    assert!(expected_windows.to_string().contains(&window.0.to_string()));

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("rachi").join("wm.sock");
    let server =
        Server::bind(&path, Arc::new(Wmd::new(Box::new(mem))), Options::default()).unwrap();
    let stopper = server.stopper();
    let serving = thread::spawn(move || server.run());

    let mut client = Client::connect(&path).unwrap();
    assert_eq!(client.hello().service, topics::SERVICE);
    assert_eq!(client.hello().topics, topics::ALL);

    let none = json!({});
    assert_eq!(
        client.request(topics::WORKSPACES, none.clone()).unwrap(),
        expected_workspaces
    );
    assert_eq!(
        client.request(topics::WINDOWS, none.clone()).unwrap(),
        expected_windows
    );
    assert_eq!(
        client.request(topics::OUTPUTS, none.clone()).unwrap(),
        expected_outputs
    );
    let caps: WmCaps = serde_json::from_value(client.request(topics::CAPS, none).unwrap()).unwrap();
    assert_eq!(caps.module, "wm.mem");
    assert_eq!(caps.contract, rachi_wm::CONTRACT_VERSION);
    let names: Vec<&str> = expected_caps.iter().map(|cap| cap.name()).collect();
    assert_eq!(caps.caps, names);

    drop(client);
    stopper.stop();
    serving.join().unwrap();
}
