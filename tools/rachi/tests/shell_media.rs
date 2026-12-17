//! The media source of the shell (`Rachi.Shell.Sources.MediaSource`, D-007: the section "music") against a
//! FAKE MPRIS player on a private `dbus-daemon`: Quickshell offscreen runs `apps/rachi-shell/tests/media-probe.qml`
//! with that bus as its session bus. The bus of the machine and its players are never in reach.
//!
//! The bus here has a configuration of its own with no service directory: a session bus with the system's
//! configuration starts the desktop services of the machine when a client asks for one by name, and Qt asks
//! (the portal). Nothing can be started by this one, and it runs with an empty environment.

mod common;

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::quickshell::{Probe, quickshell_missing, runtime_dir};
use tempfile::TempDir;
use zbus::connection::Builder;
use zbus::object_server::InterfaceRef;
use zbus::{Connection, ObjectPath, OwnedVariant, Variant, block_on};

const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
const MICROSECONDS: i64 = 1_000_000;

/// A `dbus-daemon` that can start nothing: its configuration names no service directory, its socket is in
/// the directory of the test, and it has no environment to hand on.
struct QuietBus {
    daemon: Child,
    address: String,
}

impl QuietBus {
    fn start(scratch: &Path) -> Self {
        let config = scratch.join("bus.conf");
        let text = format!(
            "<busconfig>\n  <type>session</type>\n  <listen>unix:path={}</listen>\n  <auth>EXTERNAL</auth>\n  \
             <policy context=\"default\">\n    <allow send_destination=\"*\" eavesdrop=\"true\"/>\n    \
             <allow eavesdrop=\"true\"/>\n    <allow own=\"*\"/>\n  </policy>\n</busconfig>\n",
            scratch.join("bus").display()
        );
        fs::write(&config, text).unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--nopidfile", "--print-address"])
            .env_clear()
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is installed");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
        }
    }
}

impl Drop for QuietBus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// What the fake player is and what it was asked.
struct Track {
    playing: bool,
    title: String,
    art: String,
    shuffle: bool,
    asked: Vec<String>,
}

type Shared = Arc<Mutex<Track>>;

struct Root;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {}

    fn quit(&self) {}

    #[zbus(property)]
    fn identity(&self) -> &str {
        "Fake player"
    }

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Player {
    track: Shared,
}

impl Player {
    fn note(&self, what: &str) {
        self.track.lock().unwrap().asked.push(what.to_owned());
    }
}

fn owned(value: Variant<'_>) -> OwnedVariant {
    value.try_to_owned().unwrap()
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        self.note("next");
    }

    fn previous(&self) {
        self.note("previous");
    }

    fn play_pause(&self) {
        self.note("play-pause");
    }

    fn play(&self) {
        self.note("play");
    }

    fn pause(&self) {
        self.note("pause");
    }

    fn stop(&self) {
        self.note("stop");
    }

    fn seek(&self, _offset: i64) {}

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        if self.track.lock().unwrap().playing {
            "Playing"
        } else {
            "Paused"
        }
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedVariant> {
        let track = self.track.lock().unwrap();
        let identifier = ObjectPath::try_from("/org/mpris/MediaPlayer2/track/1").unwrap();
        HashMap::from([
            (
                "mpris:trackid".to_owned(),
                owned(Variant::ObjectPath(identifier)),
            ),
            (
                "xesam:title".to_owned(),
                owned(Variant::from(track.title.clone())),
            ),
            (
                "xesam:artist".to_owned(),
                owned(Variant::from(vec!["Nils Frahm".to_owned()])),
            ),
            (
                "mpris:artUrl".to_owned(),
                owned(Variant::from(track.art.clone())),
            ),
            (
                "mpris:length".to_owned(),
                owned(Variant::I64(498 * MICROSECONDS)),
            ),
        ])
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        192 * MICROSECONDS
    }

    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.track.lock().unwrap().shuffle
    }

    #[zbus(property)]
    fn set_shuffle(&mut self, shuffle: bool) {
        let mut track = self.track.lock().unwrap();
        track.shuffle = shuffle;
        track.asked.push(format!("shuffle {shuffle}"));
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

/// A private bus with the fake player on it, and Quickshell reading that bus.
struct Stage {
    _scratch: TempDir,
    _bus: QuietBus,
    connection: Connection,
    track: Shared,
    probe: Probe,
}

impl Stage {
    fn start(playing: bool, art: &str, watch: bool) -> Option<Self> {
        if quickshell_missing() {
            return None;
        }
        let scratch = TempDir::new().unwrap();
        let runtime = runtime_dir(scratch.path());
        let bus = QuietBus::start(scratch.path());
        let track = Arc::new(Mutex::new(Track {
            playing,
            title: "Says".to_owned(),
            art: art.to_owned(),
            shuffle: false,
            asked: Vec::new(),
        }));
        let player = Player {
            track: Arc::clone(&track),
        };
        let connection = block_on(
            Builder::address(bus.address.as_str())
                .name("org.mpris.MediaPlayer2.fake")
                .serve_at(PLAYER_PATH, Root)
                .serve_at(PLAYER_PATH, player)
                .build(),
        )
        .unwrap();
        let nowhere = format!("unix:path={}", runtime.join("no-bus").display());
        let mut extra = vec![
            ("DBUS_SESSION_BUS_ADDRESS", bus.address.clone()),
            ("DBUS_SYSTEM_BUS_ADDRESS", nowhere),
            (
                "PIPEWIRE_REMOTE",
                runtime.join("no-pipewire").display().to_string(),
            ),
        ];
        if watch {
            extra.push(("RACHI_PROBE_WATCH", "1".to_owned()));
        }
        // Quickshell keeps its caches and its state in the directory of the test, not in the user's.
        let home = scratch.path().join("home");
        fs::create_dir(&home).unwrap();
        let own = |name: &str, folder: &str| {
            (
                name.to_owned(),
                Some(home.join(folder).display().to_string()),
            )
        };
        let env = [
            own("HOME", ""),
            own("XDG_CACHE_HOME", ".cache"),
            own("XDG_CONFIG_HOME", ".config"),
            own("XDG_DATA_HOME", ".local/share"),
            own("XDG_STATE_HOME", ".local/state"),
        ];
        let probe = Probe::start("media-probe.qml", &runtime, &env, &extra);
        Some(Self {
            _scratch: scratch,
            _bus: bus,
            connection,
            track,
            probe,
        })
    }

    fn player(&self) -> InterfaceRef<Player> {
        block_on(
            self.connection
                .object_server()
                .interface::<_, Player>(PLAYER_PATH),
        )
        .unwrap()
    }

    /// The player has another track, or the same one with another title.
    fn retitle(&self, title: &str) {
        self.track.lock().unwrap().title = title.to_owned();
        let player = self.player();
        block_on(async {
            player
                .get()
                .await
                .metadata_changed(player.signal_emitter())
                .await
        })
        .unwrap();
    }

    fn play(&self, playing: bool) {
        self.track.lock().unwrap().playing = playing;
        let player = self.player();
        block_on(async {
            player
                .get()
                .await
                .playback_status_changed(player.signal_emitter())
                .await
        })
        .unwrap();
    }

    fn asked(&self) -> Vec<String> {
        self.track.lock().unwrap().asked.clone()
    }

    fn wait_asked(&self, wanted: &[&str]) {
        for _ in 0..200 {
            if self.asked() == wanted {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(self.asked(), wanted);
    }
}

#[test]
fn the_source_shows_the_player_and_asks_it() {
    let Some(stage) = Stage::start(true, "file:///nowhere/cover.png", false) else {
        return;
    };
    // The properties of the player arrive one by one; the line that has all of them is waited for.
    said(
        &stage,
        "media true|true|Says|Nils Frahm|file:///nowhere/cover.png|498|false|true|true|false|true|false",
    );
    // It plays, so the toggle of the source is a pause for the player.
    stage.retitle("ask:toggle");
    stage.wait_asked(&["pause"]);
    stage.retitle("ask:next");
    stage.wait_asked(&["pause", "next"]);
    stage.retitle("ask:previous");
    stage.retitle("ask:shuffle");
    stage.wait_asked(&["pause", "next", "shuffle true"]);
    // It pauses: the bar has nothing playing, the section keeps the player.
    stage.play(false);
    assert!(
        said(&stage, "media true|false|").starts_with("media true|false|ask:shuffle|Nils Frahm|")
    );
}

#[test]
fn a_cover_that_is_not_a_local_file_is_not_shown() {
    let Some(stage) = Stage::start(true, "https://covers.invalid/says.png", false) else {
        return;
    };
    said(
        &stage,
        "media true|true|Says|Nils Frahm||498|false|true|true|false|true|false",
    );
    // And no later line shows it either.
    let later = stage.probe.drain(Duration::from_millis(500));
    assert!(
        later.iter().all(|line| !line.contains("covers.invalid")),
        "{later:?}"
    );
}

/// The next line of the probe that starts with `prefix`, within half a minute however much else it says:
/// a source that speaks every second must fail a test, not keep it waiting.
fn said(stage: &Stage, prefix: &str) -> String {
    let until = Instant::now() + Duration::from_secs(30);
    while Instant::now() < until {
        let lines = stage.probe.drain(Duration::from_millis(100));
        if let Some(line) = lines.into_iter().find(|line| line.starts_with(prefix)) {
            return line;
        }
    }
    panic!("no PROBE line `{prefix}` in time");
}

/// The whole seconds of the position the probe says within `window`, however often it speaks.
fn positions(stage: &Stage, window: Duration) -> Vec<String> {
    let until = Instant::now() + window;
    let mut found = Vec::new();
    while Instant::now() < until {
        let lines = stage.probe.drain(Duration::from_millis(100));
        found.extend(
            lines
                .into_iter()
                .filter(|line| line.starts_with("position")),
        );
    }
    found
}

#[test]
fn the_position_is_read_only_while_something_watches_and_the_player_plays() {
    let Some(unwatched) = Stage::start(true, "", false) else {
        return;
    };
    said(&unwatched, "media true|true|Says");
    let quiet = positions(&unwatched, Duration::from_millis(2500));
    assert!(
        quiet.iter().all(|line| line == "position 192"),
        "nobody watches: {quiet:?}"
    );
    drop(unwatched);

    let watched = Stage::start(true, "", true).unwrap();
    said(&watched, "media true|true|Says");
    said(&watched, "position 193");
    said(&watched, "position 194");
    watched.play(false);
    said(&watched, "media true|false|");
    let paused = positions(&watched, Duration::from_millis(2500));
    assert!(paused.len() <= 1, "paused, it stands: {paused:?}");
}
