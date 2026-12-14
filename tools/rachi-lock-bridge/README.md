# rachi-lock-bridge

The helper that the QML of `rachi-lock` (`apps/rachi-lock`) starts with a `Process`. It is how the QML reaches
the Rust verifier (22.2, ADR-0042 p. 4); why a helper process and not a QML module: see
[apps/rachi-lock](../../apps/rachi-lock/README.md).

- Its standard input and output are anonymous pipes owned by the QML. Lines in (`rachi_lock_core::lines`):
  `locked`, `unlocked`, `check <password>`; lines out: `granted` or `denied`. No named socket carries a
  password.
- It starts `rachi-lock-auth` (the program beside it) with `rachi_auth::Verifier`, one child at a time. A
  child that died or fell out of step is replaced before the next attempt; an attempt on a dying child is a
  failure, never a success. One attempt waits at most 15 s (PAM holds a wrong answer for 3 s).
- It serves `lock.sock` (`lock.state`, `lock.event`): `{"locked": bool}`. `locked` is set when the QML
  reports that the compositor confirmed the lock; `rachi lock` waits for it.
- After `unlocked` it stops `rachi-lock.service` (`systemctl --user stop`), so `Restart=always` does not
  bring the lock back after a normal unlock.

The pipe closing (the QML died) ends it. It never reads a password from anywhere but the pipe and never
writes one anywhere.
