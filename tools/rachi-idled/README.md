# rachi-idled

The idle daemon of a user session (spec 22.1, 19.1 row "Простой"); it replaces `swayidle`. Unit:
`distributions/arch/packaging/lock/rachi-idle.service` (not enabled by the package). The program only wires the
parts of `rachi-idle-daemon` together: system bus, compositor, signals, loop.

Idle times come from `~/.config/rachi/power.toml` (tables `[ac]` and `[battery]`, keys `lock_s` 300, `screen_off_s` 330,
`sleep_s` 0; `0` = never; `rachi config`), the power source from upower. A change of the file applies without a restart.

Before sleep `rachi lock` runs while a logind delay inhibitor is held; the inhibitor goes only after it returned, also when
it failed. The daemon needs `WAYLAND_DISPLAY` (the compositor must offer `ext-idle-notify-v1`) and `NIRI_SOCKET` in its
environment. When the compositor or the bus is not there, or goes away, it exits with code 1 so that the service manager
starts it again; SIGTERM exits 0.

Tests: `tests/daemon.rs` (exit without a bus and without a compositor). The rest is in `rachi-idle-daemon` and
`tools/rachi/tests/idle.rs`.

```
cargo nextest run -p rachi-idled
```
