# rachi-lock

The lock screen of the session (22.2, ADR-0042 p. 4): a Quickshell instance with `WlSessionLock`
(`ext-session-lock-v1`). **Placeholder**: a plain surface and one password field, no styling. The design
comes with the owner (M9 T64). No Rust crate here: the code is QML, and the Rust parts are
`tools/rachi-lock-bridge` and `tools/rachi-lock-auth`.

| File | Does |
|---|---|
| `shell.qml` | the entry: `WlSessionLock` with `locked: true` from the start (a restart after a crash locks again), one `TextField` on the surface, disabled between `paused` and `resumed`, with one plain line of the time left (placeholder, the look comes with the owner) |
| `LockHost.qml` | the host adapter: starts `rachi-lock-bridge` with `Process`, sends `check <password>`, `locked`, `unlocked` (its property `locked`, bound to `WlSessionLock.secure`) and gets `granted`, `denied`, `paused <seconds>` or `resumed` (an unknown line is ignored, never a grant). A bridge that exits is started again half a second later and told `locked` if the session is (one that ended in order after `granted` is not: it stopped the unit; one that died after `granted` before it read `unlocked` is replaced by one that is told `unlocked` and stops the unit in its place, so the unit never stays active over an open session); the exit of a bridge never unlocks, and the attempts are counted in the bridge's record, so a new bridge goes on with the same count and pause. A new bridge has said nothing yet, so the field is open until it says `paused` |
| `tests/probe.qml`, `tests/probe_granted.qml` | not installed: the probes of `tools/rachi-lock-bridge/tests/lock_host.rs`, which runs the adapter offscreen against a bridge that is killed while locked, and against one that dies right after `granted` |

Installed to `/usr/share/rachi/lock/`; `rachi-lock.service` (`distributions/arch/packaging/lock/`) runs
`quickshell -p` on that directory.

## How the QML reaches the verifier, and why a helper process

Three ways were possible:

1. **A cxx-qt object in `Rachi.Core`** that owns a `rachi_auth::Verifier`. It would put the Qt build into the
   path of the most security-sensitive code, and `Rachi.Core` is the module of the *shell* (a plugin or a
   shell replacement loads it): the verifier would be reachable from there. Rejected.
2. **A socket** (`rachi-ipc`, as `ShellHost.qml` does for the shell). 22.2 forbids it: no named socket may
   take password attempts, or another process of the same user could send some.
3. **A helper process the QML starts itself** (chosen): `Process` in Quickshell gives anonymous pipes
   (standard input and output) that only the lock process owns. `rachi-lock-bridge` reads attempts from the
   pipe and asks the checking child through `rachi_auth::Verifier`. The check is off the UI thread because it
   is another process; a slow PAM answer (the `pam_faildelay` of 3 s) blocks only the bridge. The bridge
   respawns the verifier when its child died and waits up to 15 s for an answer.

The QML never holds the verifier, and no file, argument, environment variable or socket carries a password.
"Only the lock process owns" holds for names: there is nothing with a name to send a password to. The lock's
Quickshell is an ordinary process of the user, though, and its ends of the pipes can be opened again through
`/proc/<pid>/fd` by another process of that user; what that gives, as seen in a VM, is in
[tools/rachi-lock-bridge](../../tools/rachi-lock-bridge/README.md), "What another process of the user can still do".

## The locked signal

The QML reports `locked` to the bridge when `WlSessionLock.secure` becomes true (the compositor confirmed).
The bridge keeps it as `{"locked": true}` on `lock.sock` (`lock.state`, `lock.event`) — state, never a
password. `rachi lock` waits for it. After a granted password the QML unlocks and says `unlocked`; the
bridge stops the unit, so `Restart=always` brings the lock back only after a crash.

## Checks

- `cargo test -p rachi-lock-bridge --test lock_host`: `LockHost.qml` under Quickshell, offscreen, with a fake
  bridge that is killed twice: each time a new one is started, told `locked` and gets the next attempt, and
  nothing is granted; and with a fake bridge that dies right after `granted`: a second one is started, told
  `unlocked`, and no third one follows. No lock is taken there.
- The lock itself runs only in a VM: `lock_client_crash`, `lock_shell_crash`, `lock_attempt_backoff` and
  `session_lock_password_isolation` of `crates/rachi-vmtest/tests/lock.rs`
  (`scripts/vmtest-live.sh <image.iso> <dir> lock_client_crash`), on the live image with niri, passwords typed
  on the machine's keyboard through the real PAM stack.
