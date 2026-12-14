# rachi-lock-auth

The child process of `rachi-lock` that checks a password (22.2, ADR-0042 point 4). It reads
requests from its standard input, which the parent made an anonymous `socketpair` end, and
answers yes or no, nothing else. It takes no argument and reads no environment variable; the
protocol is in `rachi-auth`.

## Backends

- Release build: `Refusing`, which says no to everything, until the PAM backend (service
  `rachi-lock`) is added.
- Tests: a fake backend behind the cargo feature `fake-backend`. The feature is switched on only
  by the crate's own dev-dependency, so the binary of a normal build has no code for it and no
  flag or variable that could select it. The fake accepts `correct-horse`; a password that starts
  with `hang` never gets an answer (to kill the child in the middle of a check).

## Exit

0 when the parent closes the stream, non-zero when a frame is broken or too large.
