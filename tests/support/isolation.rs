//! What every test that starts a D-Bus daemon or a Qt program uses, so that no test can start or reach a
//! service of the machine it runs on. Included by path (`#[path = ".../tests/support/isolation.rs"]`): the
//! tests of several workspaces share this one file. `tools/rachi-dev/tests/host_isolation.rs` fails when a
//! test starts `dbus-daemon`, Quickshell or `qmltestrunner` any other way.
//!
//! - [`Bus`]: a `dbus-daemon` whose configuration names no service directory, so it can start nothing by
//!   name (a bus with the system's session configuration starts the desktop services of the machine when a
//!   client asks for one, and Qt asks). Its socket is in a directory of its own and it has no environment
//!   to hand on. A test that needs activation gives its own directory of service files ([`Bus::with_services`]).
//! - [`isolate`]: the environment of a child that is a Qt (or GTK) program: nothing inherited but a short
//!   list, a home and a runtime directory of its own, both buses and the accessibility bus at an address
//!   where nothing listens, no accessibility bridge, no portal.
//! - [`quickshell_present`]: the question every such test asks first.
//! - [`Scratch`]: a directory that goes with its owner.

#![allow(dead_code)]

use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// The variables a child keeps from the test's own environment: where programs, libraries, fonts and QML
/// modules are, and the language. Everything else is set here or absent.
pub const KEPT: &[&str] = &[
    "PATH",
    "LANG",
    "LC_ALL",
    "TMPDIR",
    "LD_LIBRARY_PATH",
    "FONTCONFIG_FILE",
    "FONTCONFIG_PATH",
    "QT_PLUGIN_PATH",
    "QML_IMPORT_PATH",
    "QML2_IMPORT_PATH",
];

/// A directory under the temporary directory, removed when dropped.
pub struct Scratch {
    directory: PathBuf,
}

impl Scratch {
    pub fn new(purpose: &str) -> Self {
        let name = format!(
            "rachi-{purpose}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let directory = std::env::temp_dir().join(name);
        fs::create_dir_all(&directory).expect("a temporary directory can be made");
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        Self { directory }
    }

    pub fn path(&self) -> &Path {
        &self.directory
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

/// A bus for one test, which can start nothing the test did not give it.
pub struct Bus {
    daemon: Child,
    pub address: String,
    _scratch: Scratch,
}

impl Bus {
    pub fn start() -> Self {
        Self::configured(None)
    }

    /// A bus that may start the services whose files are in `services`, a directory of the test.
    pub fn with_services(services: &Path) -> Self {
        Self::configured(Some(services))
    }

    /// The configuration: one socket in `directory`, the peer's own uid as the only proof, everything
    /// allowed between the peers, and no service directory unless the test names one.
    pub fn config(directory: &Path, services: Option<&Path>) -> String {
        let service_dir = services
            .map(|path| format!("  <servicedir>{}</servicedir>\n", path.display()))
            .unwrap_or_default();
        format!(
            "<busconfig>\n  <type>session</type>\n  <listen>unix:path={}</listen>\n  <auth>EXTERNAL</auth>\n{service_dir}  \
             <policy context=\"default\">\n    <allow send_destination=\"*\" eavesdrop=\"true\"/>\n    \
             <allow eavesdrop=\"true\"/>\n    <allow own=\"*\"/>\n  </policy>\n</busconfig>\n",
            directory.join("bus").display()
        )
    }

    fn configured(services: Option<&Path>) -> Self {
        let scratch = Scratch::new("bus");
        let config = scratch.path().join("bus.conf");
        fs::write(&config, Self::config(scratch.path(), services)).unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--nopidfile", "--print-address"])
            .env_clear()
            .stdin(Stdio::null())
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
            _scratch: scratch,
        }
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// The environment of `command` becomes one of its own under `home`, a directory of the test: see the
/// head of this file. What the test sets on the command afterwards (a bus of its own, a runtime directory
/// it already has) stands.
pub fn isolate<'c>(command: &'c mut Command, home: &Path) -> &'c mut Command {
    let runtime = home.join("run");
    for folder in [".config", ".cache", ".local/share", ".local/state", "run"] {
        fs::create_dir_all(home.join(folder)).expect("the home of the test can be made");
    }
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();
    let nowhere = format!("unix:path={}", runtime.join("no-bus").display());
    command.env_clear();
    for name in KEPT {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env("HOME", home)
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("DBUS_SESSION_BUS_ADDRESS", &nowhere)
        .env("DBUS_SYSTEM_BUS_ADDRESS", &nowhere)
        .env("AT_SPI_BUS_ADDRESS", &nowhere)
        .env("PIPEWIRE_REMOTE", runtime.join("no-pipewire"))
        .env("NO_AT_BRIDGE", "1")
        .env("QT_NO_XDG_DESKTOP_PORTAL", "1")
        .env("QT_ACCESSIBILITY", "0")
        .env("QT_QPA_PLATFORM", "offscreen")
        .env("QS_DISABLE_CRASH_HANDLER", "1")
}

/// Whether Quickshell is installed and answers, asked the isolated way too.
pub fn quickshell_present() -> bool {
    let scratch = Scratch::new("quickshell-version");
    let mut command = Command::new("quickshell");
    isolate(&mut command, scratch.path())
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success())
}
