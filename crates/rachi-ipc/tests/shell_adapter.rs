//! The QML adapter of the shell (`apps/rachi-shell`, `Rachi.Shell.Ipc`) against a real `rachi-ipc` server in a
//! temporary directory. Quickshell runs offscreen with `apps/rachi-shell/tests/probe.qml`, which opens no
//! window and prints one `PROBE` line per report of the adapter. The sources of the bar that listen to a
//! daemon (`Rachi.Shell.Sources`) are run the same way with `tests/sources-probe.qml`, against servers that
//! answer as `rachi-wmd`, `rachi-inputd` and `agentctl daemon` do. Without Quickshell the tests skip, and
//! `REQUIRE_QT=1` (the `qml` job of CI) turns the skip into a failure.

#[path = "../../../tests/support/isolation.rs"]
mod isolation;

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rachi_ipc::server::{Options, Publisher, Reply, Request, Server, Service, Stopper};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use serde_json::{Value, json};

const SOON: Duration = Duration::from_secs(20);

struct Level(u64);

impl Service for Level {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: "probe".to_owned(),
            version: "0.0.0".to_owned(),
            topics: vec!["probe.level".to_owned()],
        }
    }

    fn request(&self, _request: Request, reply: Reply) {
        reply.send(Ok(Value::Null));
    }

    fn state(&self, topic: &str) -> Option<Value> {
        (topic == "probe.level").then(|| json!(self.0))
    }
}

struct Daemon {
    publisher: Publisher,
    stopper: Stopper,
    thread: Option<JoinHandle<()>>,
}

impl Daemon {
    fn start(socket: &Path, level: u64) -> Self {
        let server = Server::bind(socket, Arc::new(Level(level)), Options::default()).unwrap();
        Self {
            publisher: server.publisher(),
            stopper: server.stopper(),
            thread: Some(thread::spawn(move || server.run())),
        }
    }

    fn stop(&mut self) {
        self.stopper.stop();
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Quickshell with the probe; killed when the test ends, also on a panic.
struct Probe {
    child: Child,
    lines: Receiver<String>,
}

impl Probe {
    fn start(socket: &Path, runtime: &Path, root: &Path) -> Self {
        let variables = [("RACHI_SHELL_SOCKET", socket.display().to_string())];
        Self::start_config("probe.qml", &variables, runtime, root)
    }

    /// Quickshell with a config of `apps/rachi-shell/tests` and the variables it reads. Nothing of the
    /// machine's own session is in reach: no display, and both buses are named in the empty runtime directory.
    fn start_config(
        config: &str,
        variables: &[(&str, String)],
        runtime: &Path,
        root: &Path,
    ) -> Self {
        let import_path = format!(
            "{}:{}",
            root.join("apps/rachi-shell").display(),
            root.join("qml").display()
        );
        let mut command = Command::new("sh");
        isolation::isolate(&mut command, &runtime.join("home"));
        let mut child = command
            .args(["-c", "exec quickshell --no-color -p \"$1\" 2>&1", "sh"])
            .arg(root.join("apps/rachi-shell/tests").join(config))
            .env("QML_IMPORT_PATH", import_path)
            .env("XDG_RUNTIME_DIR", runtime)
            .envs(
                variables
                    .iter()
                    .map(|(name, value)| (*name, value.as_str())),
            )
            .stdout(Stdio::piped())
            .spawn()
            .expect("quickshell starts");
        let output = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                eprintln!("quickshell: {line}");
                if let Some(report) = line.split("PROBE ").nth(1) {
                    sender.send(report.trim().to_owned()).ok();
                }
            }
        });
        Self { child, lines }
    }

    fn next(&self) -> String {
        self.lines
            .recv_timeout(SOON)
            .expect("the adapter reported in time")
    }

    fn next_matching(&self, prefix: &str) -> String {
        loop {
            let line = self.next();
            if line.starts_with(prefix) {
                return line;
            }
        }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn quickshell_missing() -> bool {
    let present = isolation::quickshell_present();
    if !present {
        assert_ne!(
            std::env::var("REQUIRE_QT").as_deref(),
            Ok("1"),
            "REQUIRE_QT=1, a missing Quickshell is a failure"
        );
        eprintln!("shell_adapter: SKIPPED, quickshell not found");
    }
    !present
}

struct Scene {
    socket: PathBuf,
    runtime: PathBuf,
    _directory: tempfile::TempDir,
}

fn scene() -> Scene {
    let directory = tempfile::tempdir().unwrap();
    let runtime = directory.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    Scene {
        socket: directory.path().join("rachi").join("probe.sock"),
        runtime,
        _directory: directory,
    }
}

#[test]
fn adapter_gets_state_then_events() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let daemon = Daemon::start(&scene.socket, 7);
    let probe = Probe::start(&scene.socket, &scene.runtime, &repository_root());

    assert_eq!(probe.next_matching("state"), r#"state {"probe.level":7}"#);
    daemon.publisher.publish("probe.level", json!(8)).unwrap();
    assert_eq!(probe.next_matching("event"), "event probe.level 8");
}

#[test]
fn adapter_reconnects_after_daemon_restart() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let mut daemon = Daemon::start(&scene.socket, 1);
    let probe = Probe::start(&scene.socket, &scene.runtime, &repository_root());
    assert_eq!(probe.next_matching("state"), r#"state {"probe.level":1}"#);

    daemon.stop();
    assert_eq!(probe.next_matching("ready"), "ready false");
    thread::sleep(Duration::from_millis(600));
    let _restarted = Daemon::start(&scene.socket, 2);

    assert_eq!(probe.next_matching("state"), r#"state {"probe.level":2}"#);
}

/// How often each thread of process `pid` gave the processor up by itself since it began, by thread: each
/// time a thread wakes for a timer or an event and goes back to sleep, its number grows by one. Read from the
/// kernel's account of the process this test started.
fn wakeups(pid: u32) -> std::collections::BTreeMap<String, u64> {
    let tasks = PathBuf::from(format!("/proc/{pid}/task"));
    std::fs::read_dir(tasks)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|task| {
            let status = std::fs::read_to_string(task.path().join("status")).ok()?;
            let count = status
                .lines()
                .find_map(|line| line.strip_prefix("voluntary_ctxt_switches:"))?
                .trim()
                .parse::<u64>()
                .ok()?;
            Some((task.file_name().to_string_lossy().into_owned(), count))
        })
        .collect()
}

/// The wakeups between two readings, over the threads that lived through both.
fn woken(
    before: &std::collections::BTreeMap<String, u64>,
    after: &std::collections::BTreeMap<String, u64>,
) -> u64 {
    before
        .iter()
        .filter_map(|(thread, count)| Some(after.get(thread)?.saturating_sub(*count)))
        .sum()
}

/// M9 T83: a daemon that is not there costs nothing. After the first tries the adapter waits for the socket
/// to appear in its directory: over half a minute it tries nothing and no thread of the shell wakes. A daemon
/// that starts then is joined within a second.
#[test]
fn adapter_rests_without_a_daemon_and_joins_one_that_appears() {
    const REST: Duration = Duration::from_secs(30);
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let probe = Probe::start(&scene.socket, &scene.runtime, &repository_root());
    assert_eq!(probe.next_matching("attempt"), "attempt 1");
    thread::sleep(TRIES);
    let tried = attempts(&probe);
    assert!(tried <= 5, "the first tries are few: {tried} more");
    let before = wakeups(probe.child.id());
    thread::sleep(REST);
    let woke = woken(&before, &wakeups(probe.child.id()));
    let tried: Vec<String> = probe.lines.try_iter().collect();
    assert_eq!(tried, Vec::<String>::new(), "nothing is tried at rest");
    assert_eq!(woke, 0, "no thread of the shell woke in {REST:?}");

    let started = std::time::Instant::now();
    let daemon = Daemon::start(&scene.socket, 3);
    assert_eq!(probe.next_matching("state"), r#"state {"probe.level":3}"#);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(1), "joined in {took:?}");
    daemon.publisher.publish("probe.level", json!(4)).unwrap();
    assert_eq!(probe.next_matching("event"), "event probe.level 4");
}

/// The tries the client makes before it rests take under four seconds.
const TRIES: Duration = Duration::from_secs(6);

fn attempts(probe: &Probe) -> usize {
    probe
        .lines
        .try_iter()
        .filter(|line| line.starts_with("attempt"))
        .count()
}

/// M9 T83: the directory of the socket is there and other daemons bind their sockets in it. That wakes
/// nobody: only the client's own socket appearing makes it try.
#[test]
fn adapter_does_not_try_when_another_socket_appears_beside_its_own() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    std::fs::create_dir(scene.socket.parent().unwrap()).unwrap();
    let probe = Probe::start(&scene.socket, &scene.runtime, &repository_root());
    assert_eq!(probe.next_matching("attempt"), "attempt 1");
    thread::sleep(TRIES);
    attempts(&probe);

    let _other = Daemon::start(&scene.socket.with_file_name("other.sock"), 1);
    thread::sleep(Duration::from_secs(2));
    assert_eq!(attempts(&probe), 0, "another daemon's socket is not ours");

    let started = std::time::Instant::now();
    let _daemon = Daemon::start(&scene.socket, 5);
    assert_eq!(probe.next_matching("state"), r#"state {"probe.level":5}"#);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(1), "joined in {took:?}");
}

/// M9 T83: a daemon that stays away longer than the tries last is joined when it comes back, by its socket
/// appearing again, and not by asking for it meanwhile.
#[test]
fn adapter_joins_a_daemon_that_comes_back_after_the_tries_ended() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let mut daemon = Daemon::start(&scene.socket, 1);
    let probe = Probe::start(&scene.socket, &scene.runtime, &repository_root());
    assert_eq!(probe.next_matching("state"), r#"state {"probe.level":1}"#);

    daemon.stop();
    assert_eq!(probe.next_matching("ready"), "ready false");
    thread::sleep(TRIES);
    attempts(&probe);
    thread::sleep(Duration::from_secs(2));
    assert_eq!(
        attempts(&probe),
        0,
        "nothing is tried while the daemon is away"
    );

    let started = std::time::Instant::now();
    let _restarted = Daemon::start(&scene.socket, 2);
    assert_eq!(probe.next_matching("state"), r#"state {"probe.level":2}"#);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(1), "joined in {took:?}");
}

/// A stand-in for one daemon the bar listens to: one event topic with a state that can be replaced, and a
/// record of every request it was sent. `answers` is what a request for a topic is answered with.
struct Stand {
    service: &'static str,
    topic: &'static str,
    /// The topics it answers requests for.
    requests: &'static [&'static str],
    state: Mutex<Value>,
    answers: Mutex<Vec<(&'static str, Value)>>,
    asked: Mutex<Vec<(String, Value)>>,
}

impl Stand {
    fn new(service: &'static str, topic: &'static str, state: Value) -> Arc<Self> {
        Arc::new(Self {
            service,
            topic,
            requests: match service {
                "wm" => &["wm.workspaces", "wm.focus"],
                "notify" => &[
                    "notify.event",
                    "notify.set_dnd",
                    "notify.dismiss",
                    "notify.invoke_action",
                    "notify.clear",
                    "notify.seen",
                    "notify.forget",
                ],
                _ => &[],
            },
            state: Mutex::new(state),
            answers: Mutex::new(Vec::new()),
            asked: Mutex::new(Vec::new()),
        })
    }

    fn answer(&self, topic: &'static str, value: Value) {
        let mut answers = self.answers.lock().unwrap();
        answers.retain(|(known, _)| *known != topic);
        answers.push((topic, value));
    }

    fn asked(&self, topic: &str) -> Vec<Value> {
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .filter(|(known, _)| known == topic)
            .map(|(_, data)| data.clone())
            .collect()
    }
}

impl Service for Stand {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: self.service.to_owned(),
            version: "0.0.0".to_owned(),
            topics: [self.topic]
                .iter()
                .chain(self.requests)
                .map(|topic| (*topic).to_owned())
                .collect(),
        }
    }

    fn request(&self, request: Request, reply: Reply) {
        let answers = self.answers.lock().unwrap();
        let answer = answers
            .iter()
            .find(|(topic, _)| *topic == request.topic)
            .map_or(Value::Null, |(_, value)| value.clone());
        self.asked
            .lock()
            .unwrap()
            .push((request.topic, request.data));
        reply.send(Ok(answer));
    }

    /// `notify` also has the state of its events: a topic without one is not subscribed.
    fn state(&self, topic: &str) -> Option<Value> {
        if self.service == "notify" && topic == "notify.event" {
            return Some(json!({"dnd": false, "active": [], "history_count": 0, "recent": []}));
        }
        (topic == self.topic).then(|| self.state.lock().unwrap().clone())
    }
}

struct StandDaemon {
    stand: Arc<Stand>,
    publisher: Publisher,
    stopper: Stopper,
    thread: Option<JoinHandle<()>>,
}

impl StandDaemon {
    fn start(socket: &Path, stand: Arc<Stand>) -> Self {
        let server = Server::bind(socket, stand.clone(), Options::default()).unwrap();
        Self {
            stand,
            publisher: server.publisher(),
            stopper: server.stopper(),
            thread: Some(thread::spawn(move || server.run())),
        }
    }

    fn stop(&mut self) {
        self.stopper.stop();
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

impl Drop for StandDaemon {
    fn drop(&mut self) {
        self.stop();
    }
}

fn workspace(id: u64, output: &str, active: bool) -> Value {
    json!({"id": id, "name": null, "output": output, "index": id, "active": active, "windows": []})
}

fn wait_for(what: &str, holds: impl Fn() -> bool) {
    for _ in 0..200 {
        if holds() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("{what}: not in time");
}

#[test]
fn desktop_source_follows_the_wm_daemon_and_asks_it_for_the_focus() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let first = json!([workspace(1, "A", true), workspace(2, "A", false)]);
    let stand = Stand::new(
        "wm",
        "wm.event",
        json!({"workspaces": first, "windows": [], "outputs": []}),
    );
    let mut daemon = StandDaemon::start(&scene.socket, stand);
    let variables = [
        ("RACHI_PROBE_DESKTOP", scene.socket.display().to_string()),
        ("RACHI_PROBE_FOCUS", "2".to_owned()),
    ];
    let probe = Probe::start_config(
        "sources-probe.qml",
        &variables,
        &scene.runtime,
        &repository_root(),
    );

    // A source that cannot be made is left out and the others are made.
    assert_eq!(probe.next_matching("made"), "made true true");
    assert_eq!(probe.next_matching("desktop"), "desktop false null");
    assert_eq!(
        probe.next_matching("desktop true"),
        format!("desktop true {first}")
    );
    wait_for("the focus was asked", || {
        daemon.stand.asked("wm.focus") == [json!({"target": "workspace", "id": 2})]
    });

    // An event says that something moved; the list is asked again as a whole and shown.
    let second = json!([
        workspace(1, "A", false),
        workspace(2, "A", true),
        workspace(3, "B", true)
    ]);
    daemon.stand.answer("wm.workspaces", second.clone());
    daemon
        .publisher
        .publish(
            "wm.event",
            json!({"event": "workspace_changed", "workspace": workspace(2, "A", true)}),
        )
        .unwrap();
    assert_eq!(
        probe.next_matching("desktop true"),
        format!("desktop true {second}")
    );
    let asked = daemon.stand.asked("wm.workspaces").len();
    assert_eq!(asked, 1);

    // A change of the focused window moves no workspace: nothing is asked.
    daemon
        .publisher
        .publish("wm.event", json!({"event": "window_focused", "id": 5}))
        .unwrap();
    thread::sleep(Duration::from_millis(400));
    assert_eq!(daemon.stand.asked("wm.workspaces").len(), asked);

    // The daemon goes: the source says so, and the bar hides the workspaces.
    daemon.stop();
    assert_eq!(probe.next_matching("desktop false"), "desktop false null");
}

#[test]
fn layout_and_agents_sources_show_the_state_and_every_change() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let layout_socket = scene.socket.with_file_name("input.sock");
    let agents_socket = scene.socket.with_file_name("agentctl.sock");
    let layout = StandDaemon::start(
        &layout_socket,
        Stand::new(
            "input",
            "input.layout",
            json!({"name": "us", "short": "US"}),
        ),
    );
    let account = |name: &str, active: bool, weekly: f64| {
        json!({"name": name, "active": active, "limits": [
            {"kind": "session", "label": "5 hours", "used": 0.9, "resetsAtMs": 5, "aged": false},
            {"kind": "weekly", "label": "7 days", "used": weekly, "resetsAtMs": 1_800_000_000_000_i64, "aged": false},
        ]})
    };
    let agents = StandDaemon::start(
        &agents_socket,
        Stand::new(
            "agentctl",
            "agentctl.status",
            json!({"accounts": [account("spare", false, 0.5), account("main", true, 0.25)]}),
        ),
    );
    let variables = [
        ("RACHI_PROBE_LAYOUT", layout_socket.display().to_string()),
        ("RACHI_PROBE_AGENTS", agents_socket.display().to_string()),
    ];
    let probe = Probe::start_config(
        "sources-probe.qml",
        &variables,
        &scene.runtime,
        &repository_root(),
    );

    assert_eq!(probe.next_matching("layout true"), "layout true us US");
    assert_eq!(
        probe.next_matching("agents true main 25 1"),
        "agents true main 25 1800000000000"
    );
    layout
        .publisher
        .publish("input.layout", json!({"name": "ru", "short": "RU"}))
        .unwrap();
    assert_eq!(
        probe.next_matching("layout true ru RU"),
        "layout true ru RU"
    );

    // Another account becomes the one in use; its weekly window has no known reset.
    let mut spare = account("spare", true, 0.5);
    spare["limits"][1]["resetsAtMs"] = Value::Null;
    agents
        .publisher
        .publish(
            "agentctl.status",
            json!({"accounts": [spare, account("main", false, 0.25)]}),
        )
        .unwrap();
    assert_eq!(
        probe.next_matching("agents true spare 50"),
        "agents true spare 50 NaN"
    );

    // No account: nothing to show.
    agents
        .publisher
        .publish("agentctl.status", json!({"accounts": []}))
        .unwrap();
    assert_eq!(
        probe.next_matching("agents false  NaN"),
        "agents false  NaN NaN"
    );
}

/// What the section "agents" of the island reads: every account of the status with its limits, as the
/// daemon gave them, and again after a change.
#[test]
fn agents_source_keeps_every_account_and_limit_for_the_section() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let agents_socket = scene.socket.with_file_name("agentctl.sock");
    let account = |name: &str, active: bool, session: f64| {
        json!({"name": name, "active": active, "limits": [
            {"kind": "session", "label": "5 hours", "used": session, "resetsAtMs": 1_800_000_000_000_i64, "aged": false},
            {"kind": "weekly", "label": "7 days", "used": 0.25, "resetsAtMs": null, "aged": false},
        ]})
    };
    let agents = StandDaemon::start(
        &agents_socket,
        Stand::new(
            "agentctl",
            "agentctl.status",
            json!({"accounts": [account("main", true, 0.5), account("spare", false, 0.0)]}),
        ),
    );
    let variables = [("RACHI_PROBE_AGENTS", agents_socket.display().to_string())];
    let probe = Probe::start_config(
        "sources-probe.qml",
        &variables,
        &scene.runtime,
        &repository_root(),
    );
    let said = |line: String| -> Value {
        serde_json::from_str(line.strip_prefix("accounts ").unwrap()).unwrap()
    };
    let first = said(probe.next_matching("accounts [{"));
    assert_eq!(first[0]["name"], "main");
    assert_eq!(first[0]["active"], true);
    assert_eq!(first[0]["limits"][0]["kind"], "session");
    assert_eq!(first[0]["limits"][0]["used"], 0.5);
    assert_eq!(first[0]["limits"][0]["resetsAtMs"], 1_800_000_000_000_i64);
    assert_eq!(first[0]["limits"][1]["resetsAtMs"], Value::Null);
    assert_eq!(first[1]["name"], "spare");
    assert_eq!(first[1]["limits"].as_array().unwrap().len(), 2);

    agents
        .publisher
        .publish(
            "agentctl.status",
            json!({"accounts": [account("main", true, 0.75)]}),
        )
        .unwrap();
    let changed = said(probe.next_matching("accounts [{"));
    assert_eq!(changed.as_array().unwrap().len(), 1);
    assert_eq!(changed[0]["limits"][0]["used"], 0.75);
}

/// The view of `notify.view` as `rachi-notifyd` gives it, with nothing in it.
fn notify_view(dnd: bool) -> Value {
    json!({"dnd": dnd, "items": [], "groups": [], "count": 0, "unread": 0, "urgent": false, "toasts": []})
}

#[test]
fn notify_source_follows_the_daemon_and_asks_it_for_do_not_disturb() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let socket = scene.socket.with_file_name("notify.sock");
    let stand = Stand::new("notify", "notify.view", notify_view(false));
    stand.answer("notify.set_dnd", json!({"dnd": true, "changed": true}));
    let mut daemon = StandDaemon::start(&socket, stand);
    let variables = [
        ("RACHI_PROBE_NOTIFY", socket.display().to_string()),
        ("RACHI_PROBE_DND", "true".to_owned()),
    ];
    let probe = Probe::start_config(
        "sources-probe.qml",
        &variables,
        &scene.runtime,
        &repository_root(),
    );

    // Not available until the daemon answered; then its view.
    assert_eq!(probe.next_matching("notify"), "notify false false");
    assert_eq!(probe.next_matching("notify true"), "notify true false");
    // The probe asks for do not disturb once; the source waits for the daemon's next view.
    wait_for("the daemon is asked for do not disturb", || {
        daemon.stand.asked("notify.set_dnd") == [json!({"on": true})]
    });
    daemon
        .publisher
        .publish("notify.event", json!({"type": "dnd_changed", "on": true}))
        .unwrap();
    daemon
        .publisher
        .publish("notify.view", notify_view(true))
        .unwrap();
    assert_eq!(probe.next_matching("notify true"), "notify true true");
    // A change from elsewhere is followed.
    daemon
        .publisher
        .publish("notify.view", notify_view(false))
        .unwrap();
    assert_eq!(probe.next_matching("notify true"), "notify true false");

    // The daemon goes: nothing to switch.
    daemon.stop();
    assert_eq!(probe.next_matching("notify false"), "notify false false");
}

/// A notification as `rachi-notifyd` writes it in its events.
fn notification(id: u64, urgency: &str, actions: Value) -> Value {
    json!({"id": id, "app": "Mail", "summary": format!("Letter {id}"), "body": "Hello\nthere",
        "urgency": urgency, "actions": actions, "hints": {"app-icon": "mail"}, "shown_at": 1000 + id, "held": false})
}

/// A notification as `rachi-notifyd` writes it in its view.
fn item(id: u64, urgency: &str, active: bool, actions: Value) -> Value {
    json!({"id": id, "app": "Mail", "summary": format!("Letter {id}"), "body": "Hello\nthere", "urgency": urgency,
        "actions": actions, "icon": "mail", "tone": 386, "at": 1000 + id, "active": active})
}

fn view_of(items: Value, unread: usize, urgent: bool, toasts: Value) -> Value {
    let count = items.as_array().map_or(0, Vec::len);
    json!({"dnd": false, "items": items.clone(), "groups": [{"app": "Mail", "items": items}], "count": count,
        "unread": unread, "urgent": urgent, "toasts": toasts})
}

#[test]
fn notify_source_keeps_the_notifications_and_answers_them_through_the_daemon() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let socket = scene.socket.with_file_name("notify.sock");
    let open = json!([{"key": "open", "label": "Open"}]);
    let seven = item(7, "normal", true, open.clone());
    let five = item(5, "normal", false, json!([]));
    let state = view_of(json!([seven, five]), 1, false, json!([seven]));
    let stand = Stand::new("notify", "notify.view", state);
    let mut daemon = StandDaemon::start(&socket, stand);
    let variables = [
        ("RACHI_PROBE_NOTIFY", socket.display().to_string()),
        ("RACHI_PROBE_ANSWER", "7".to_owned()),
    ];
    let probe = Probe::start_config(
        "sources-probe.qml",
        &variables,
        &scene.runtime,
        &repository_root(),
    );

    // The view as the daemon gives it.
    assert_eq!(
        probe.next_matching("items 2"),
        "items 2 first 7 unread 1 urgent false toasts 1"
    );
    // The probe answers 7 with its first action, closes it and opens the history; the daemon is asked.
    wait_for(
        "the daemon is asked to invoke, dismiss and count as seen",
        || {
            daemon.stand.asked("notify.invoke_action") == [json!({"id": 7, "key": "open"})]
                && daemon.stand.asked("notify.dismiss") == [json!({"id": 7})]
                && daemon.stand.asked("notify.seen") == [json!({})]
        },
    );
    // A new critical one arrives and pops; the next view has it.
    let nine = item(9, "critical", true, json!([]));
    daemon
        .publisher
        .publish(
            "notify.event",
            json!({"type": "posted", "notification": notification(9, "critical", json!([])), "replaced": false, "toast": true}),
        )
        .unwrap();
    assert_eq!(
        probe.next_matching("arrived"),
        "arrived 9 critical pops true"
    );
    daemon
        .publisher
        .publish(
            "notify.view",
            view_of(json!([nine, seven, five]), 1, true, json!([seven, nine])),
        )
        .unwrap();
    assert_eq!(
        probe.next_matching("items 3"),
        "items 3 first 9 unread 1 urgent true toasts 2"
    );
    // The daemon says 7 went; under do not disturb a normal one arrives and does not pop.
    daemon
        .publisher
        .publish(
            "notify.event",
            json!({"type": "closed", "id": 7, "reason": "dismissed", "code": 2}),
        )
        .unwrap();
    assert_eq!(probe.next_matching("gone"), "gone 7 kept false");
    daemon
        .publisher
        .publish(
            "notify.event",
            json!({"type": "posted", "notification": notification(10, "normal", json!([])), "replaced": false, "toast": false}),
        )
        .unwrap();
    assert_eq!(
        probe.next_matching("arrived"),
        "arrived 10 normal pops false"
    );
    daemon.stop();
    assert_eq!(
        probe.next_matching("items 0"),
        "items 0 first - unread 0 urgent false toasts 0"
    );
}

#[test]
fn a_source_without_its_daemon_is_not_available_and_the_others_work() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let layout_socket = scene.socket.with_file_name("input.sock");
    let _layout = StandDaemon::start(
        &layout_socket,
        Stand::new(
            "input",
            "input.layout",
            json!({"name": "us", "short": "US"}),
        ),
    );
    // The desktop has a socket nobody serves, the agents have none at all, the layout answers nonsense later.
    let variables = [
        ("RACHI_PROBE_DESKTOP", scene.socket.display().to_string()),
        ("RACHI_PROBE_LAYOUT", layout_socket.display().to_string()),
    ];
    let probe = Probe::start_config(
        "sources-probe.qml",
        &variables,
        &scene.runtime,
        &repository_root(),
    );

    assert_eq!(probe.next_matching("desktop"), "desktop false null");
    assert_eq!(probe.next_matching("agents"), "agents false  NaN NaN");
    assert_eq!(probe.next_matching("layout true"), "layout true us US");
    _layout
        .publisher
        .publish("input.layout", json!("nonsense"))
        .unwrap();
    assert_eq!(probe.next_matching("layout false"), "layout false");
}
