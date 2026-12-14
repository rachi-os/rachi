# rachi-notifyd

The notification daemon of a user (05.1). This crate is the D-Bus part: `org.freedesktop.Notifications`
on the session bus over `rachi-notify-core`. The `notify.*` ipc topics and the `rachi notify` CLI come later (T23)
and drive the same `Daemon`.

## Interface

`Notify`, `CloseNotification`, `GetCapabilities`, `GetServerInformation`; signals `NotificationClosed`, `ActionInvoked`.
Capabilities are exactly what is done: `actions`, `body` (plain text, no markup). Server information:
`rachi-notifyd`, `RachiOS`, crate version, specification `1.2`.

- `Notify`: `replaces_id` 0 is «none»; the `urgency` hint (byte 0 low, 1 normal, 2 critical; absent or other is
  normal); flat `actions` become key/label pairs (an odd last item is dropped); `expire_timeout` through
  `Expire::from_wire`; bool/integer/string hints are kept (the app icon as `app-icon`), other kinds are not.
- `CloseNotification` closes with reason 3. An id that is not active is not an error and sends no signal.
- Expiry: reason 1, sent when the deadline of `rachi-notify-core` passes.

## Library API (for T23)

`Daemon::serve(builder, store, clock)` takes the name on the bus the builder connects to; `start_timer()` runs the
thread that sleeps until `next_deadline()` (woken by every change) and calls `tick()`; `tick()` closes what is due
and sends `NotificationClosed(id, 1)`. `dismiss(id)` closes with reason 2; `invoke_action(id, key)` sends
`ActionInvoked` and then closes as dismissed unless the `resident` hint is set; both answer `false` when nothing
matches. `with_store` reads or changes the store (do-not-disturb, history). `clock::FakeClock` moves only on
`advance`, so tests call `tick()` themselves.

## Check

`cargo nextest run -p rachi-notifyd`. The tests start their own `dbus-daemon` (a private bus; the session bus is never used).
