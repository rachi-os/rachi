# rachi-lock-bridge

The helper that the QML of `rachi-lock` (`apps/rachi-lock`) starts with a `Process`. It is how the QML reaches
the Rust verifier (22.2, ADR-0042 p. 4); why a helper process and not a QML module: see
[apps/rachi-lock](../../apps/rachi-lock/README.md).

- Its standard input and output are anonymous pipes owned by the QML. Lines in (`rachi_lock_core::lines`):
  `locked`, `unlocked`, `check <password>`; lines out: `granted`, `denied`, `paused <seconds>`, `resumed`.
  Any other line in is ignored; only the exact line `granted` unlocks. No named socket carries a password.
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
| `guard` | one attempt, in this order: refuse during a pause (the child is not asked, nothing is counted); make sure a child is running (none: the attempt is `denied`, not counted, nobody saw the password); count it wrong and write the record; ask the child; a right answer clears the record |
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

The pipe closing (the QML died) ends it. It never reads a password from anywhere but the pipe and never
writes one anywhere.
