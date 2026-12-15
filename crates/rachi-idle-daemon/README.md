# rachi-idle-daemon

The parts of `rachi-idled` (spec 22.1, 19.1 row "Простой"): the sources of events and what the actions touch.
Decisions are in `rachi-idle-core`. Split from the tool so that the tests of `rachi lock` can run the real loop.

| Module | Does |
|---|---|
| `wayland` | `ext-idle-notify-v1` through `wayland-client` 0.31 and `wayland-protocols` 0.32 (pure Rust backend, no `libwayland`). One notification per stage that is not `0`, made with `get_idle_notification`, so idle inhibitors of clients hold the timers back as the protocol has it. `Arm::arm` replaces them when the timeouts change |
| `logind` | over zbus on the system bus: the delay inhibitor (`Inhibit("sleep", "rachi-idled", …, "delay")`), `Suspend`, the signals `PrepareForSleep` and the session's `Lock` (session of `XDG_SESSION_ID`, else the user's display session, asked of logind's `auto` by its `Id`: the signal never comes from `auto` itself) |
| `upower` | the power source: `OnBattery` of `org.freedesktop.UPower` and its change signal. No upower on the bus means mains, logged once; looked for again every 30 s |
| `settings` | `power.toml` of the user (`rachi-config`, tables `[ac]` and `[battery]`, keys `lock_s`, `screen_off_s`, `sleep_s`, `0` = never; defaults 300, 330, 0). The file is looked at every 2 s and a valid change is applied without a restart; a broken file keeps the last good settings |
| `commands` | the programs, found on `PATH`: `rachi lock` (returns only once the session is locked) and `niri msg action power-off-monitors` / `power-on-monitors` (`rachi-wm` has no action for the screens). Screens commands run one after another |
| `runner`, `system` | the loop from `Message`s to `rachi-idle-core` actions and what each action does |

## Sleep

`PrepareForSleep(true)` runs `rachi lock`; the inhibitor is released only after it returned, also when it failed (then the
journal says so and the machine is not held awake). `PrepareForSleep(false)` switches the screens on and takes a new
inhibitor. When the compositor connection breaks the daemon exits with code 1 (the unit restarts it); SIGTERM exits 0.

No `unsafe`. Tests: settings and upower (on a private bus) here; the sleep sequence against the real `rachi lock` is
`tools/rachi/tests/idle.rs`.

```
cargo nextest run -p rachi-idle-daemon
```
