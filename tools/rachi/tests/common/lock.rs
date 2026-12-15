//! The world of `rachi lock` for a test: a FAKE lock process (the real `LockService` on `lock.sock`
//! of a temporary runtime directory), a FAKE logind on a private `dbus-daemon`, and a fake
//! `systemctl` that only records what it was asked.

use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rachi_ipc::server::{Options, Server, Stopper};
use rachi_lock_core::{LockService, LockSignal};
use zbus::connection::Builder;
use zbus::{OwnedFd, block_on};

use super::bus::Bus;

/// What the fake logind saw: the arguments of `Inhibit` and when the descriptor it gave was closed.
#[derive(Default)]
pub struct Seen {
    pub inhibits: Vec<[String; 4]>,
    pub released_at: Option<Instant>,
    /// Who took each inhibitor that was released, and when it went.
    pub releases: Vec<(String, Instant)>,
}

/// The session of the fake logind. As with the real one, signals come from this path and never from `auto`.
const SESSION_IDENTIFIER: &str = "c7";
const SESSION_PATH: &str = "/org/freedesktop/login1/session/c7";
const AUTO_SESSION_PATH: &str = "/org/freedesktop/login1/session/auto";

type Shared = Arc<Mutex<Seen>>;

struct Session;

#[zbus::interface(name = "org.freedesktop.login1.Session")]
impl Session {
    #[zbus(property)]
    fn id(&self) -> &str {
        SESSION_IDENTIFIER
    }
}

struct Logind {
    seen: Shared,
}

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Logind {
    fn get_session(&self, identifier: &str) -> zbus::fdo::Result<zbus::OwnedObjectPath> {
        if identifier == SESSION_IDENTIFIER {
            Ok(zbus::ObjectPath::from_static_str_unchecked(SESSION_PATH).into())
        } else {
            Err(zbus::fdo::Error::Failed(format!("no session {identifier}")))
        }
    }

    fn inhibit(&self, what: &str, who: &str, why: &str, mode: &str) -> OwnedFd {
        let (mut reader, writer) = std::io::pipe().unwrap();
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .inhibits
            .push([what, who, why, mode].map(str::to_owned));
        let seen = Arc::clone(&self.seen);
        let who = who.to_owned();
        thread::spawn(move || {
            let mut rest = Vec::new();
            let _ = reader.read_to_end(&mut rest);
            let moment = Instant::now();
            let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
            seen.released_at = Some(moment);
            seen.releases.push((who, moment));
        });
        std::os::fd::OwnedFd::from(writer).into()
    }
}

pub struct World {
    directory: tempfile::TempDir,
    bus: Bus,
    _logind: zbus::Connection,
    pub seen: Shared,
    signal: Arc<LockSignal>,
    stopper: Stopper,
    serving: Option<JoinHandle<()>>,
}

impl World {
    /// Everything up, the session unlocked.
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let sockets = directory.path().join("rachi");
        fs::create_dir(&sockets).unwrap();
        fs::set_permissions(&sockets, fs::Permissions::from_mode(0o700)).unwrap();
        let service = Arc::new(LockService::new());
        let server = Server::bind(
            &sockets.join("lock.sock"),
            service.clone(),
            Options::default(),
        )
        .unwrap();
        let signal = Arc::new(LockSignal::new(service, server.publisher()));
        let stopper = server.stopper();
        let serving = thread::spawn(move || server.run());
        let bus = Bus::start();
        let seen = Shared::default();
        let logind = block_on(
            Builder::address(bus.address.as_str())
                .name("org.freedesktop.login1")
                .serve_at(
                    "/org/freedesktop/login1",
                    Logind {
                        seen: Arc::clone(&seen),
                    },
                )
                .serve_at(AUTO_SESSION_PATH, Session)
                .build(),
        )
        .unwrap();
        let world = Self {
            directory,
            bus,
            _logind: logind,
            seen,
            signal,
            stopper,
            serving: Some(serving),
        };
        world.put_systemctl();
        world
    }

    fn fake_bin(&self) -> PathBuf {
        self.directory.path().join("bin")
    }

    fn systemctl_log(&self) -> PathBuf {
        self.directory.path().join("systemctl.log")
    }

    fn put_systemctl(&self) {
        fs::create_dir(self.fake_bin()).unwrap();
        let script = self.fake_bin().join("systemctl");
        let text = format!(
            "#!/bin/sh\necho \"$@\" >> {}\n",
            self.systemctl_log().display()
        );
        fs::write(&script, text).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// What the fake `systemctl` was asked, one line per call.
    pub fn systemctl_calls(&self) -> Vec<String> {
        fs::read_to_string(self.systemctl_log())
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The lock process reports `locked` after `delay`; returns when it did and at what moment.
    pub fn lock_after(&self, delay: Duration) -> JoinHandle<Instant> {
        let signal = Arc::clone(&self.signal);
        thread::spawn(move || {
            thread::sleep(delay);
            let moment = Instant::now();
            signal.set(true);
            moment
        })
    }

    pub fn rachi(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rachi"))
            .arg("lock")
            .args(arguments)
            .env_clear()
            .env("PATH", self.fake_bin())
            .env("XDG_RUNTIME_DIR", self.directory.path())
            .env("HOME", self.directory.path())
            .env("DBUS_SYSTEM_BUS_ADDRESS", &self.bus.address)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    /// Runs a command line of the idle unit through `sh -c`, as `swayidle` does, with `rachi` standing
    /// for the program of the test; only the fake `systemctl` is on the path.
    pub fn shell(&self, command: &str) -> Output {
        let (program, rest) = command.split_once(' ').expect("a program and arguments");
        assert!(program.ends_with("/rachi"), "{program}");
        Command::new("/bin/sh")
            .arg("-c")
            .arg(format!("{} {rest}", env!("CARGO_BIN_EXE_rachi")))
            .env_clear()
            .env("PATH", self.fake_bin())
            .env("XDG_RUNTIME_DIR", self.directory.path())
            .env("HOME", self.directory.path())
            .env("DBUS_SYSTEM_BUS_ADDRESS", &self.bus.address)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    /// The bus address of the private system bus the fake logind is on.
    pub fn bus_address(&self) -> &str {
        &self.bus.address
    }

    /// The directory that stands for `XDG_RUNTIME_DIR` and `HOME`, and the fake `systemctl`'s.
    pub fn runtime_dir(&self) -> &std::path::Path {
        self.directory.path()
    }

    pub fn fake_bin_dir(&self) -> PathBuf {
        self.fake_bin()
    }

    /// The fake logind sends `PrepareForSleep(starting)`.
    pub fn prepare_for_sleep(&self, starting: bool) {
        block_on(self._logind.emit_signal(
            None::<&str>,
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "PrepareForSleep",
            &starting,
        ))
        .unwrap();
    }

    /// The fake logind sends the `Lock` signal of the session.
    pub fn logind_lock(&self) {
        block_on(self._logind.emit_signal(
            None::<&str>,
            SESSION_PATH,
            "org.freedesktop.login1.Session",
            "Lock",
            &(),
        ))
        .unwrap();
    }

    /// Waits until the fake logind saw its descriptor closed; `None` after the patience.
    pub fn released_at(&self, patience: Duration) -> Option<Instant> {
        let until = Instant::now() + patience;
        loop {
            let released = self
                .seen
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .released_at;
            if released.is_some() || Instant::now() >= until {
                return released;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn released_now(&self) -> bool {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .released_at
            .is_some()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stopper.stop();
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}
