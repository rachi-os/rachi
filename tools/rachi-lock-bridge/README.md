# rachi-lock-bridge

The helper that the QML of `rachi-lock` (`apps/rachi-lock`) starts with a `Process`. It is how the QML reaches
the Rust verifier (22.2, ADR-0042 p. 4); why a helper process and not a QML module: see
[apps/rachi-lock](../../apps/rachi-lock/README.md).

- Its standard input and output are anonymous pipes owned by the QML. Lines in (`rachi_lock_core::lines`):
  `locked`, `unlocked`, `check <password>`; lines out: `granted`, `denied`, `paused <seconds>`, `resumed`.
  Any other line in is ignored; only the exact line `granted` unlocks. No named socket carries a password.
- Before it reads a line it makes itself a process that the user's other processes may not look at
  (`PR_SET_DUMPABLE` 0): a pipe, unlike a socketpair, can be opened again through `/proc/<pid>/fd`, and a
  password passes through the memory. After that neither its files nor its memory can be opened by another
  process of the user, `ptrace` is refused, and a crash leaves no core file (`tests/closed_process.rs`).
- It starts `rachi-lock-auth` (the program beside it) with `rachi_auth::Verifier`, one child at a time. A
  child that died or fell out of step is replaced before the next attempt; an attempt on a dying child is a
  failure, never a success. One attempt waits at most 15 s (PAM holds a wrong answer for 3 s).
- It serves `lock.sock` (`lock.state`, `lock.event`): `{"locked": bool}`. `locked` is set when the QML
  reports that the compositor confirmed the lock; `rachi lock` waits for it.
- After `unlocked` it stops `rachi-lock.service` (`systemctl --user stop`), so `Restart=always` does not
  bring the lock back after a normal unlock.

## The growing pause (22.2, owner decision 2026-12-15)

3 wrong passwords in a row close the input for 5 minutes, 2 more for 15, 2 more for 20, and every 2 more for 20
again (the last part is our reading); a right password resets everything. The steps are data in
`rachi_lock_core::ladder` (a pure state: wrong in a row and the end of the pause; time is an input).

| Module | Does |
|---|---|
| `guard` | one attempt, in this order: refuse during a pause (the child is not asked, nothing is counted); make sure a child is running (none: the attempt is `denied`, not counted, nobody saw the password); an empty password (an Enter in an empty field) is asked but never counted: it guesses nothing, and it is the password of a user who has none (`nullok`); count it wrong and write the record; ask the child; a right answer clears the record |
| `conversation` | the lines; tells `paused` on start into a pause, when a wrong password begins one, and instead of an answer to a `check` during one; tells `resumed` when it ends (looks every second, so a pause that ended in suspend is told at once) |
| `clock` | `CLOCK_BOOTTIME` through `rustix`: a change of the wall clock cannot shorten a pause, sleep keeps counting |
| `store` | the record file, mode 0600 in a 0700 directory, written to a sibling and renamed |

The record is `$XDG_RUNTIME_DIR/rachi/lock-attempts.json` (`UserPaths::lock_attempts_file`), not in
`$XDG_STATE_HOME`: the lock exists only inside a session, a reboot ends the session and the next one starts with
a right password in the greeter, and a `CLOCK_BOOTTIME` value means nothing after a reboot. Format:
`{"version":1,"wrong":3,"paused_until_ms":1300000}`, the end in milliseconds since boot, absent when no pause
runs (see `rachi_lock_core::record`). It never holds a password, and no log line or topic carries a count.

Because the wrong password is counted and written **before** the child sees it, a crash of the child, of the
bridge or of the whole lock in between leaves the attempt counted: a child that dies while checking is a wrong
attempt, and after a restart the pause and the count are the same.

Damaged record (cannot be read, not JSON, other version, unknown field): it is taken as the first step reached
just now, a pause of 5 minutes and a count of 3, and the record is rewritten. It opens nothing (a password is
still needed), gives no free tries, and ends by itself after the pause, so it cannot lock the user out for good.
A missing record is a clean start. An end of pause further off than the longest pause (a copy from another boot,
a hand edit) is cut to the longest pause from now. A record that cannot be written is logged (the error kind
only) and counting goes on in memory for this run.

The pause is not restarted by an attempt during it, and not shortened by one: the end is fixed when the wrong
password that began it is counted.

If the bridge itself dies, the QML starts a new one (`LockHost.qml`): it reads the same record, so the count
and a running pause are the same, and it is told `locked` again. `tests/lock_host.rs` runs that adapter under
Quickshell (offscreen, skipped without `quickshell`; `REQUIRE_QT=1` makes the skip a failure) with a fake
bridge that is killed.

## What another process of the user can still do

22.2 promises that no named socket, FIFO or bus name takes password attempts, and the VM scenario
`session_lock_password_isolation` holds the lock to that: `lock.sock` tells the locked state and refuses
everything else, the pipes and the socket are anonymous and held by the lock, the bridge and the child only,
the bridge and the child are closed to `/proc`, a second bridge beside the running one exits (the socket
answers), removing or rewriting the record does not lift a pause of the bridge that runs, and stopping the
unit does not open the session.

It is not a wall against a program that already runs as the user. Seen in the VM on 2026-12-15 (QEMU, the live
image, `kernel.yama.ptrace_scope` 1), each done by a process of the session user while locked:

| Way | Result |
|---|---|
| ask PAM's helper directly (`unix_chkpwd <user> nullok`, password on its standard input) | exit 0 for the right password, 7 for a wrong one; no pause, no count |
| an own `rachi-lock-bridge` with another `XDG_RUNTIME_DIR` | answers `denied` and `granted` with a record of its own |
| `check <password>` written into the lock's Quickshell end of the pipe (`/proc/<quickshell>/fd/<n>`; Quickshell is an ordinary process, a pipe can be opened again there) | taken as an attempt and counted in the record (1 became 2), so it goes through the same guard as a typed one |
| `granted` written into the Quickshell end of the bridge's output pipe, the same way | **the session opens without a password** |
| stop the unit, start an own lock client that takes the lock and gives it up (`swaylock`, then `SIGUSR1`) | **the session opens without a password**: `ext-session-lock-v1` lets a new client take over a lock whose client is gone |
| kill the bridge after rewriting the record | the new bridge believes the record: this is how the scenario `lock_attempt_backoff` gets past a pause |
| the memory of the lock's Quickshell (`/proc/<pid>/mem`) | refused by the kernel's ptrace restriction (`ptrace_scope` 1), not by us |

So the pause and the lock protect against a person at the keyboard, not against a program of the same user;
the user can also put a drop-in over `rachi-lock.service` or change the `PATH` the bridge is found on.
The owner accepted this limit on 2026-12-15 (22.2): closing the two ways in bold would need a lock process the
user cannot reach and a compositor that binds a lock to its client, and a program that runs as the user can
read the user's files and replace the lock anyway.

The pipe closing (the QML died) ends it. It never reads a password from anywhere but the pipe and never
writes one anywhere.
