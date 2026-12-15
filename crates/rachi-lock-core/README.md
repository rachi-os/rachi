# rachi-lock-core

What the pieces of the lock screen agree on (22.2, ADR-0042 p. 4); no I/O of its own except the socket service.

| Module | Holds |
|---|---|
| `topics` | `SERVICE` (`lock`, the socket `lock.sock`), `STATE` (`lock.state`, a request), `EVENT` (`lock.event`, state first, then on change), `UNIT` (`rachi-lock.service`) |
| `service` | `LockService` (the `rachi-ipc` service: `{"locked": bool}`) and `LockSignal` (`set(locked)`: remember, then publish when it changed) |
| `lines` | the lines between the QML and `rachi-lock-bridge`: `Request` (`locked`, `unlocked`, `check <password>`) and `Answer` (`granted`, `denied`, `paused <seconds>`, `resumed`) |
| `ladder` | the growing pause as pure data and state: `STEPS` (after 3: 300 s, after 5: 900 s, after 7: 1200 s, then every 2 more: 1200 s), `Ladder` (`count_wrong`, `remaining`, `clear`; time is a `Duration` since boot given in) |
| `record` | the text of the attempt record (`{"version":1,"wrong":3,"paused_until_ms":…}`): `render`, `parse` (`None` for anything damaged) |
| `errors` | `lock.timeout`, `lock.start_failed` (code 1 both) |

Used by `rachi-lock-bridge` (the real signal), `rachi lock` (the wait) and the fake lock of the tests of `rachi lock`
(the same `LockService`, so the fake cannot drift from the real contract). `lock.sock` carries state only: no
password ever passes it.
