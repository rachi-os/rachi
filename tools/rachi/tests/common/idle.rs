//! The user unit of `rachi-idled`, read as text, and the daemon itself running in the test process
//! against the world of `rachi lock`: the real `rachi lock`, the fake lock, the fake logind.
//! Only the compositor is a fake.

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rachi_idle_core::{PowerSource, Schedule, Settings, Timeouts};
use rachi_idle_daemon::commands::Commands;
use rachi_idle_daemon::logind;
use rachi_idle_daemon::message::Message;
use rachi_idle_daemon::runner::{Exit, run};
use rachi_idle_daemon::system::{Arm, System};
use zbus::block_on;
use zbus::connection::Builder;

use super::lock::World;

pub const UNIT: &str = "rachi-idle.service";

pub fn repository_file(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|cause| panic!("{}: {cause}", path.display()))
}

pub fn unit() -> String {
    repository_file(&format!("distributions/arch/packaging/lock/{UNIT}"))
}

/// Every value of `key=` outside comments.
pub fn setting(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix(&format!("{key}=")))
        .map(str::to_owned)
        .collect()
}

/// The compositor of the test: remembers what was armed.
struct FakeCompositor(Arc<Mutex<Vec<Schedule>>>);

impl Arm for FakeCompositor {
    fn arm(&self, schedule: &Schedule) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(schedule.clone());
    }
}

/// The settings the daemon of a test starts with: lock and screens off as shipped, sleep after 20 minutes.
pub const SETTINGS: Settings = Settings {
    ac: Timeouts {
        lock_s: 300,
        screen_off_s: 330,
        sleep_s: 1200,
    },
    battery: Timeouts {
        lock_s: 120,
        screen_off_s: 150,
        sleep_s: 600,
    },
};

pub struct Daemon {
    mailbox: Sender<Message>,
    exit: Option<JoinHandle<Exit>>,
    armed: Arc<Mutex<Vec<Schedule>>>,
    directory: PathBuf,
}

impl Daemon {
    /// The daemon on the bus of `world`; its `rachi lock` is the real one with `--timeout-ms`.
    pub fn start(world: &World, lock_timeout_ms: u64) -> Self {
        let directory = world.runtime_dir().to_path_buf();
        let bus = block_on(Builder::address(world.bus_address()).build()).unwrap();
        let (mailbox, inbox) = mpsc::channel();
        let armed = Arc::default();
        logind::watch_sleep(&bus, mailbox.clone()).unwrap();
        logind::watch_lock(
            &bus,
            &logind::session_path(&bus, None).unwrap(),
            mailbox.clone(),
        )
        .unwrap();
        let rachi_lock = format!(
            "env -i PATH={} XDG_RUNTIME_DIR={dir} HOME={dir} DBUS_SYSTEM_BUS_ADDRESS='{}' {} lock --timeout-ms {lock_timeout_ms}; echo $? >> {dir}/lock.exit",
            world.fake_bin_dir().display(),
            world.bus_address(),
            env!("CARGO_BIN_EXE_rachi"),
            dir = directory.display(),
        );
        let screens = |word: &str| {
            vec![
                "sh".into(),
                "-c".into(),
                format!("echo {word} >> {}/screens.log", directory.display()).into(),
            ]
        };
        let commands = Commands {
            lock: vec!["sh".into(), "-c".into(), rachi_lock.into()],
            screens_off: screens("off"),
            screens_on: screens("on"),
        };
        let compositor = FakeCompositor(Arc::clone(&armed));
        let exit = thread::spawn({
            let mailbox = mailbox.clone();
            move || {
                let mut system = System::new(Box::new(compositor), bus, commands, mailbox);
                run(SETTINGS, PowerSource::Ac, &mut system, &inbox)
            }
        });
        Self {
            mailbox,
            exit: Some(exit),
            armed,
            directory,
        }
    }

    /// What the daemon asked the compositor to watch, in order.
    pub fn armed(&self) -> Vec<Schedule> {
        self.armed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The exit codes of the lock command, one line per run; empty until the first one returns.
    pub fn lock_exits(&self) -> Vec<String> {
        self.lines("lock.exit")
    }

    /// `on` and `off`, one line per screens command that ran.
    pub fn screens(&self) -> Vec<String> {
        self.lines("screens.log")
    }

    fn lines(&self, file: &str) -> Vec<String> {
        fs::read_to_string(self.directory.join(file))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub fn send(&self, event: rachi_idle_core::Event) {
        self.mailbox.send(Message::Event(event)).unwrap();
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.mailbox.send(Message::Stop);
        if let Some(exit) = self.exit.take() {
            let _ = exit.join();
        }
    }
}

/// Polls `condition` until it holds or `patience` is over.
pub fn wait_until(patience: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + patience;
    loop {
        if condition() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}
