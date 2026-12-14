//! The parent's side: starts the child and asks it, over an anonymous socketpair.

use std::io;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::frame::{read_frame, write_frame};
use crate::server::YES;

/// A running checking child and the parent's end of the pipe to it.
///
/// The child's end is its standard input, so the child opens no path and the parent passes no
/// argument or environment variable. Dropping the verifier kills and reaps the child.
pub struct Verifier {
    child: Child,
    stream: UnixStream,
    broken: bool,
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
            broken: false,
        })
    }

    pub fn child_id(&self) -> u32 {
        self.child.id()
    }

    /// How long one check waits for the answer; `None` waits for ever (the start). PAM may hold an
    /// answer for seconds after a wrong password (`pam_faildelay`), so the caller picks a limit
    /// well above that.
    pub fn set_patience(&mut self, patience: Option<Duration>) {
        let _ = self.stream.set_read_timeout(patience);
    }

    /// `true` while the child runs and no check has failed. A check that failed (a cut stream, a
    /// timeout, a wrong frame) leaves requests and answers out of step: start a new verifier.
    pub fn is_usable(&mut self) -> bool {
        !self.broken && matches!(self.child.try_wait(), Ok(None))
    }

    /// `true` only when the child answered yes. A dead child, a cut stream, an oversized
    /// password or any other answer is `false`; the password is not kept here.
    pub fn check(&mut self, password: &[u8]) -> bool {
        let answer = self.ask(password);
        self.broken |= answer.is_err();
        answer.unwrap_or(false)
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
