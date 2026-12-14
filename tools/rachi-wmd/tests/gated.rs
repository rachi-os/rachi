//! The daemon with the plugin gate: a peer in the control group of a plugin service gets only the
//! rights its manifest declared. The peer is this test process, and the control group is a fake, so
//! no real cgroup is read.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use rachi_agent::ExitCode;
use rachi_ipc::client::{Client, ClientError};
use rachi_ipc::server::{Options, Server};
use rachi_plugin::denials::{self, DenialJournal};
use rachi_plugin::identity::Resolver;
use rachi_plugin::ipc_gate::{PluginIpcGate, PluginPlace};
use rachi_plugin::receipt::{self, Receipt};
use rachi_plugin::revision;
use rachi_wm::MemCompositor;
use rachi_wmd::rights;
use rachi_wmd::service::Wmd;
use rachi_wmd::topics;
use serde_json::json;
use tempfile::TempDir;

/// Every process is in the group this names.
struct Everyone(&'static str);

impl Resolver for Everyone {
    fn cgroup_of(&self, _pid: u32) -> Option<String> {
        Some(self.0.to_owned())
    }
}

const PLUGIN_GROUP: &str = "0::/app.slice/rachi-plugin@clock.service\n";
const PLAIN_GROUP: &str = "0::/user.slice/user-1000.slice/session-2.scope\n";

/// A plugins directory with the plugin `clock` declaring `ipc` as given, with its receipt.
fn installed(root: &Path, ipc: &[&str]) -> PluginPlace {
    let place = PluginPlace {
        plugins_dir: root.join("plugins"),
        receipts_dir: root.join("receipts"),
    };
    install(&place, ipc);
    place
}

fn install(place: &PluginPlace, ipc: &[&str]) {
    let PluginPlace {
        plugins_dir,
        receipts_dir,
    } = place;
    let directory = plugins_dir.join("clock");
    fs::create_dir_all(&directory).unwrap();
    fs::create_dir_all(receipts_dir).unwrap();
    let manifest = json!({
        "schemaVersion": 1, "id": "clock", "version": "1.0.0", "api": "1", "kinds": [],
        "permissions": { "ipc": ipc },
    });
    fs::write(directory.join("manifest.json"), manifest.to_string()).unwrap();
    let receipt = Receipt::of_directory("clock", "1.0.0", &directory, vec![]).unwrap();
    receipt::write(receipts_dir, &receipt).unwrap();
}

struct Running {
    client: Client,
    journal: std::path::PathBuf,
    place: PluginPlace,
    stopper: rachi_ipc::server::Stopper,
    serving: Option<thread::JoinHandle<()>>,
    _directory: TempDir,
}

impl Running {
    fn start(group: &'static str, ipc: &[&str]) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let place = installed(directory.path(), ipc);
        let journal = directory.path().join("plugin-denials.json");
        let gate = PluginIpcGate::new(
            Everyone(group),
            vec![place.clone()],
            rights::policy(),
            DenialJournal::new(journal.clone()),
        )
        .always_refreshing();
        let mem = MemCompositor::new();
        let window = mem.spawn_window("alacritty", "shell");
        assert!(window.0 > 0);
        let options = Options {
            gate: Some(Arc::new(gate)),
            ..Options::default()
        };
        let path = directory.path().join("rachi").join("wm.sock");
        let server = Server::bind(&path, Arc::new(Wmd::new(Box::new(mem))), options).unwrap();
        let stopper = server.stopper();
        let serving = Some(thread::spawn(move || server.run()));
        let client = Client::connect(&path).unwrap();
        Self {
            client,
            journal,
            place,
            stopper,
            serving,
            _directory: directory,
        }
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

fn close_first_window(client: &mut Client) -> Result<serde_json::Value, ClientError> {
    client.request(
        topics::WINDOW_ACTION,
        json!({"window": 1, "action": "close"}),
    )
}

#[test]
fn plugin_without_right_gets_code_3_on_wm_window_action() {
    let mut running = Running::start(PLUGIN_GROUP, &["wm.read"]);
    let Err(ClientError::Refused(body)) = close_first_window(&mut running.client) else {
        panic!("the plugin was let through");
    };
    assert_eq!(body.id, "auth.required");
    assert_eq!(body.code, ExitCode::AuthRequired);
    assert_eq!(body.details["plugin"], "clock");
    assert_eq!(body.details["right"], "ipc:wm.window_action");
    assert!(running.client.request(topics::WINDOWS, json!({})).is_ok());
    assert!(running.client.subscribe(&[topics::EVENT]).is_ok());
    let kept = denials::read(&running.journal);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].right, "ipc:wm.window_action");
}

#[test]
fn plugin_with_right_passes() {
    let mut running = Running::start(PLUGIN_GROUP, &["wm.window_action", "wm.read"]);
    assert!(close_first_window(&mut running.client).is_ok());
    assert!(denials::read(&running.journal).is_empty());
}

#[test]
fn a_plugin_without_the_read_right_cannot_subscribe() {
    let mut running = Running::start(PLUGIN_GROUP, &["wm.focus"]);
    assert!(matches!(
        running.client.subscribe(&[topics::EVENT]),
        Err(ClientError::Refused(body)) if body.id == "auth.required"
    ));
}

#[test]
fn non_plugin_client_is_unaffected() {
    let mut running = Running::start(PLAIN_GROUP, &[]);
    assert!(close_first_window(&mut running.client).is_ok());
    assert!(running.client.subscribe(&[topics::EVENT]).is_ok());
    assert!(denials::read(&running.journal).is_empty());
}

#[test]
fn the_allowlist_follows_the_revision_of_the_place() {
    let mut running = Running::start(PLUGIN_GROUP, &["wm.read"]);
    assert!(close_first_window(&mut running.client).is_err());
    install(&running.place, &["wm.read", "wm.window_action"]);
    revision::bump(&running.place.receipts_dir.join("revision.json")).unwrap();
    assert!(close_first_window(&mut running.client).is_ok());
}
