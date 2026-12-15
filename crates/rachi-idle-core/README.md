# rachi-idle-core

What `rachi-idled` decides, with no I/O (spec 22.1, 19.1 row "Простой"). Time is not read here: the compositor
counts idle time and the daemon feeds the result in as events.

| Part | Holds |
|---|---|
| `Settings`, `Timeouts`, `PowerSource` | seconds per stage (`lock_s`, `screen_off_s`, `sleep_s`; `0` = never) for mains and battery; the defaults live in `rachi-config` (`power.toml`), not here |
| `Schedule`, `Stage` | what the compositor is asked to watch: only the stages that are not `0` |
| `Machine` | `start` and `handle(Event) -> Vec<Action>` |
| `Event` | idle time reached, resumed, power source changed, settings changed, `PrepareForSleep`, logind `Lock`, lock finished, inhibitor refused |
| `Action` | arm, run the lock, lock failed, screens off, screens on, suspend, take and release the sleep inhibitor, slept before locked (the wake-up came while the lock before sleep still ran) |

Rules the tests pin: a power source or settings change re-arms the timeouts and puts dark screens on (the new timers start from zero); `0` never fires; the lock runs once at a
time; before sleep the delay inhibitor is released only after the lock returned, also when it failed (the failure is
reported and the machine is not held awake); after resume the screens come on and a new inhibitor is taken.

## Check

```
cargo nextest run -p rachi-idle-core
```
