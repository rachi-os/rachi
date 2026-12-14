//! The checking child as the bridge uses it: one at a time, a new one when it died.

use std::io;
use std::time::Duration;

use rachi_auth::Verifier;

/// How long one attempt waits for the answer. `pam_faildelay` holds a wrong answer for 3 s (the
/// PAM file of the lock), so this is far above it; a child that is slower is treated as dead.
pub const PATIENCE: Duration = Duration::from_secs(15);

pub struct Attempts<Spawn> {
    spawn: Spawn,
    verifier: Option<Verifier>,
}

impl<Spawn: FnMut() -> io::Result<Verifier>> Attempts<Spawn> {
    pub fn new(spawn: Spawn) -> Self {
        Self {
            spawn,
            verifier: None,
        }
    }

    /// `true` only when the child said yes. A child that is gone or out of step is replaced
    /// before the attempt; one that fails during it makes the attempt a failure, not a success.
    pub fn check(&mut self, password: &[u8]) -> bool {
        if !self.verifier.as_mut().is_some_and(Verifier::is_usable) {
            self.verifier = None;
            let Ok(mut fresh) = (self.spawn)() else {
                return false;
            };
            fresh.set_patience(Some(PATIENCE));
            self.verifier = Some(fresh);
        }
        self.verifier
            .as_mut()
            .is_some_and(|verifier| verifier.check(password))
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn shell(script: &str) -> io::Result<Verifier> {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        Verifier::spawn(command)
    }

    const YES: &str = "while head -c 5 >/dev/null; do printf '\\000\\000\\000\\001\\001' >&0; done";

    #[test]
    fn a_child_that_died_is_replaced_before_the_next_attempt() {
        let mut scripts = vec!["exit 0", YES, YES].into_iter();
        let mut spawned = 0;
        let mut attempts = Attempts::new(|| {
            spawned += 1;
            shell(scripts.next().unwrap())
        });
        assert!(
            !attempts.check(b"x"),
            "an attempt on a dead child is a failure"
        );
        assert!(attempts.check(b"x"), "the next one meets a new child");
        assert!(attempts.check(b"y"), "and keeps it");
        drop(attempts);
        assert_eq!(spawned, 2);
    }

    #[test]
    fn a_child_that_cannot_start_fails_the_attempt() {
        let mut attempts =
            Attempts::new(|| Err(io::Error::new(io::ErrorKind::NotFound, "no program")));
        assert!(!attempts.check(b"x"));
    }
}
