# rachi-lock

The lock screen of the session (22.2, ADR-0042 p. 4): a Quickshell instance with `WlSessionLock`
(`ext-session-lock-v1`). **Placeholder**: a plain surface and one password field, no styling. The design
comes with the owner (M9 T64). No Rust crate here: the code is QML, and the Rust parts are
`tools/rachi-lock-bridge` and `tools/rachi-lock-auth`.

| File | Does |
|---|---|
| `shell.qml` | the entry: `WlSessionLock` with `locked: true` from the start (a restart after a crash locks again), one `TextField` on the surface, disabled between `paused` and `resumed`, with one plain line of the time left (placeholder, the look comes with the owner) |
| `LockHost.qml` | the host adapter: starts `rachi-lock-bridge` with `Process`, sends `check <password>`, `locked`, `unlocked` and gets `granted`, `denied`, `paused <seconds>` or `resumed` (an unknown line is ignored, never a grant) |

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

## The locked signal

The QML reports `locked` to the bridge when `WlSessionLock.secure` becomes true (the compositor confirmed).
The bridge keeps it as `{"locked": true}` on `lock.sock` (`lock.state`, `lock.event`) — state, never a
password. `rachi lock` waits for it. After a granted password the QML unlocks and says `unlocked`; the
bridge stops the unit, so `Restart=always` brings the lock back only after a crash.

## Checks only the VM can make (T45)

QML is not run on the host. To confirm in the VM: that `WlSessionLock.secure` is the property for the
`locked` event of the Quickshell in use (`onLockedChanged` is only the request); that `Process.write`
reaches the bridge's standard input; the sandbox of the unit with PAM (`RestrictAddressFamilies=AF_UNIX`);
`WAYLAND_DISPLAY` in the environment of the user manager; the case where the compositor refuses the lock.
