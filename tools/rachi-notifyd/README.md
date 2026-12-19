# rachi-notifyd

The notification daemon of a user (05.1). This crate is the D-Bus part: `org.freedesktop.Notifications`
on the session bus over `rachi-notify-core`, and the `notify.*` ipc service (socket `notify.sock` in the runtime
directory) for the shell and `rachi notify`. Both drive the same `Daemon`; the daemon works with no shell connected:
history grows and a shell that connects later gets everything in the state.

The user unit that runs it is `distributions/arch/packaging/notify/rachi-notifyd.service`, packaged with `rachi`
and not enabled by the package.

## Interface

`Notify`, `CloseNotification`, `GetCapabilities`, `GetServerInformation`; signals `NotificationClosed`, `ActionInvoked`.
Capabilities are exactly what is done: `actions`, `body` (plain text, no markup). Server information:
`rachi-notifyd`, `RachiOS`, crate version, specification `1.2`.

- `Notify`: `replaces_id` 0 is «none»; the `urgency` hint (byte 0 low, 1 normal, 2 critical; absent or other is
  normal); flat `actions` become key/label pairs (an odd last item is dropped); `expire_timeout` through
  `Expire::from_wire`; bool/integer/string hints are kept (the app icon as `app-icon`), other kinds are not.
- `value` (progress, 0–100): see `rachi-notify-core`; a replacement that only steps it does not pop up again. The timer
  thread writes the waiting steps to the history file within 1 s, and the daemon writes them when it stops.
- `CloseNotification` closes with reason 3. An id that is not active is not an error and sends no signal.
- Expiry: reason 1, sent when the deadline of `rachi-notify-core` passes.

## Library API

`Daemon::serve(builder, store, clock)` takes the name on the bus the builder connects to; `start_timer()` runs the
thread that sleeps until `next_deadline()` (woken by every change) and calls `tick()`; `tick()` closes what is due
and sends `NotificationClosed(id, 1)`. `dismiss(id)` closes with reason 2; `invoke_action(id, key)` sends
`ActionInvoked` and then closes as dismissed unless the `resident` hint is set; both answer `false` when nothing
matches. `set_dnd(on)` and `clear_history()` change the store and announce it; `on_change(listener)` registers a callback
for every change (`change::Change`: posted, closed, dnd changed, history cleared). The listener runs while the store
is locked, so the order is the order of the changes, and it must not touch the store. `with_store` reads the store (or
changes it without announcing; tests). `clock::FakeClock` moves only on
`advance`, so tests call `tick()` themselves.

## Check

`cargo nextest run -p rachi-notifyd`. The tests start their own `dbus-daemon` (a private bus; the session bus is never used).

## ipc (`ipc/`)

Service `notify`; topics (`ipc::topics`, schemas snapshotted in `tests/snapshots`):

- `notify.event`: a subscription gets the state first (`NotifyState`: `dnd`, `active` with a `held` flag per entry,
  `history_count`, `recent` = the last 50 closed with reason and code; every notification carries `tone`, the same
  number for the same program), then the events (`type` = `posted`, `closed`, `dnd_changed`, `cleared`,
  `forgotten`), in the order of the changes (ADR-0033 rule 5).
- `notify.view` (T63): what the shell draws, worked out here so the shell does no work over data (`NotifyView`):
  `items` (the active ones and those that expired unanswered, newest first), `groups` (by program, in the order
  of their newest), `count`, `unread` and `urgent` (after the last `notify.seen`), `toasts` (active, not held, not
  low; oldest first), `pinned` (a critical one is among `toasts`), `dnd`. Sent whole after every change by a thread of its own (a change listener may not read
  the store); changes that come together may give one view, and no more than one is sent in 100 ms (`ipc::throttle`): one that has to wait is worked out after the wait, so it always carries the newest state. Every item has `progress` (0–100 or null). Also a read request.
- `notify.state`: the same snapshot as a read request (for `rachi notify list`).
- Commands: `notify.dismiss {id}` -> `{dismissed}`; `notify.invoke_action {id, key}` -> `{invoked}` (sends
  `ActionInvoked`, closes unless `resident`); `notify.set_dnd {on}` -> `{dnd, changed}`; `notify.clear {active?}` -> `{removed}` (with `active` the ones on screen
  are dismissed first); `notify.seen` -> `{seen}` (everything in the view counts as seen; kept only while the daemon
  runs); `notify.forget {id}` -> `{forgotten}` (one closed notification leaves the history).
- Plugins (`ipc::rights`, as `rachi-wmd`): the commands need `ipc:notify.dismiss` etc., the reads and every
  subscription need `ipc:notify.read`; a manifest pattern `notify.*` covers both. The gate is `rachi_plugin::ipc_gate::user_gate`.
