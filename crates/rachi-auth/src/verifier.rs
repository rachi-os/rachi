//! The parent's side: starts the child and asks it, over an anonymous socketpair.

use std::io;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};

use crate::frame::{read_frame, write_frame};
use crate::server::YES;

/// A running checking child and the parent's end of the pipe to it.
///
/// The child's end is its standard input, so the child opens no path and the parent passes no
/// argument or environment variable. Dropping the verifier kills and reaps the child.
pub struct Verifier {
    child: Child,
    stream: UnixStream,
}

impl Verifier {
    /// Starts `command` with one end of a fresh socketpair as its standard input; its standard
    /// output and error are closed. The command carries no password.
    pub fn spawn(mut command: Command) -> io::Result<Self> {
        let (parent_end, child_end) = UnixStream::pair()?;
        let child = command
            .stdin(Stdio::from(std::os::fd::OwnedFd::from(child_end)))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            child,
            stream: parent_end,
        })
    }

    pub fn child_id(&self) -> u32 {
        self.child.id()
    }

    /// `true` only when the child answered yes. A dead child, a cut stream, an oversized
    /// password or any other answer is `false`; the password is not kept here.
    pub fn check(&mut self, password: &[u8]) -> bool {
        self.ask(password).unwrap_or(false)
    }

    fn ask(&mut self, password: &[u8]) -> Result<bool, crate::FrameError> {
        write_frame(&mut self.stream, password)?;
        let answer = read_frame(&mut self.stream)?;
        Ok(matches!(answer.as_deref().map(Vec::as_slice), Some([YES])))
    }
}

impl Drop for Verifier {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
