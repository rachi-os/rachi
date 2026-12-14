# rachi-auth

The password protocol of the lock screen (22.2, ADR-0042 point 4). `rachi-lock` does not check a
password itself: it starts a child process (`rachi-lock-auth`) and asks it. There is no shared
socket with password attempts, so no other process of the same user can send attempts.

## Protocol

- The parent makes an anonymous `socketpair` and gives the child one end as its standard input.
  No named socket, no file, no argument and no environment variable carries a password.
- A frame is a 4-byte big-endian length and that many bytes, at most `MAX_FRAME_BYTES` (1024).
  A longer length is refused before any payload byte is read.
- Request: one frame holding the password. Answer: one frame of one byte, `1` yes or `0` no.
  Nothing else comes back, no reason and no counter.
- The parent counts only a yes as success. A child that dies, a stream that is cut, a frame that
  is too large or any other answer is a failure.
- Every buffer that held a password (`zeroize::Zeroizing`) is zeroed when it goes out of use.

## Modules

| Module | Holds |
|---|---|
| `frame` | `write_frame`, `read_frame`, `MAX_FRAME_BYTES`, `FrameError` |
| `backend` | the trait `Backend`: `check(&Zeroizing<Vec<u8>>) -> bool` |
| `server` | `serve`: the child's loop over a stream and a backend |
| `verifier` | `Verifier`: starts the child, `check(password) -> bool`; `set_patience` (how long a check waits; `rachi-lock-bridge` uses 15 s); `is_usable` (false once the child died or a check failed: the stream is out of step, so the caller starts a new verifier); kills the child on drop |
