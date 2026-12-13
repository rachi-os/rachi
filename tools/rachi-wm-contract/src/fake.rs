//! The fixture on the fake niri: `rachi-fake-niri` is a process, so this tool
//! never links the GPL crate that holds it. The bridge reads its socket from
//! `NIRI_SOCKET`; windows are made by lines on the fake's stdin.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

use rachi_wm::bridge::BridgeCompositor;
use rachi_wm::contract::Fixture;
use rachi_wm::{Compositor, WindowId};
use tempfile::TempDir;

use crate::opened::Before;

const SOCKET_NAME: &str = "niri.fake.sock";
const SOCKET_ENV: &str = "NIRI_SOCKET";

struct Console {
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl Console {
    fn say(&mut self, command: &str) -> String {
        let stdin = self.stdin.as_mut().expect("the fake's stdin");
        writeln!(stdin, "{command}").expect("write to the fake");
        self.read_line()
    }

    fn read_line(&mut self) -> String {
        let mut line = String::new();
        self.stdout
            .read_line(&mut line)
            .expect("read from the fake");
        line.trim().to_owned()
    }
}

pub struct FakeProcessFixture {
    compositor: BridgeCompositor,
    console: Mutex<Console>,
    process: Child,
    _directory: TempDir,
}

impl FakeProcessFixture {
    /// Starts `fake_program`, waits for it to print its socket, and starts the bridge on that socket.
    pub fn start(fake_program: &Path) -> Result<Self, String> {
        let directory = tempfile::tempdir().map_err(|cause| cause.to_string())?;
        let mut process = Command::new(fake_program)
            .arg(directory.path().join(SOCKET_NAME))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|cause| format!("{} cannot be started: {cause}", fake_program.display()))?;
        let stdin = process.stdin.take();
        let stdout = process.stdout.take().ok_or("the fake has no stdout")?;
        let mut console = Console {
            stdin,
            stdout: BufReader::new(stdout),
        };
        let socket = console.read_line();
        if socket.is_empty() {
            return Err("the fake niri printed no socket path".to_owned());
        }
        let bridge = rachi_wm::bridge::bridge_program().map_err(|cause| cause.to_string())?;
        let compositor =
            BridgeCompositor::spawn_with(&bridge, vec![(SOCKET_ENV.to_owned(), socket)])
                .map_err(|cause| cause.to_string())?;
        Ok(Self {
            compositor,
            console: Mutex::new(console),
            process,
            _directory: directory,
        })
    }

    fn console(&self) -> std::sync::MutexGuard<'_, Console> {
        self.console.lock().expect("the fake's console")
    }
}

impl Fixture for FakeProcessFixture {
    fn compositor(&self) -> &dyn Compositor {
        &self.compositor
    }

    fn spawn_window(&self, app_id: &str, _title: &str) -> WindowId {
        let before = Before::read(&self.compositor);
        let printed = self.console().say(&format!("spawn {app_id}"));
        let id: u64 = printed
            .parse()
            .unwrap_or_else(|_| panic!("the fake answered {printed:?} to spawn"));
        assert_eq!(
            before.wait_for(&self.compositor, app_id),
            WindowId(id),
            "the window the fake made"
        );
        WindowId(id)
    }

    fn close_window(&self, id: WindowId) {
        let answer = self.console().say(&format!("close {}", id.0));
        assert_eq!(answer, "ok", "the fake closing window {}", id.0);
    }

    fn reload_state(&self) {}
}

impl Drop for FakeProcessFixture {
    fn drop(&mut self) {
        self.console().stdin.take();
        let _ = self.process.wait();
    }
}
