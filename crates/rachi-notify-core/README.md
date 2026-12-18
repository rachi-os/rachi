# rachi-notify-core

The pure core of `rachi-notifyd` (05.1): the notification model, the active list, a bounded history
and do-not-disturb. No D-Bus, no async runtime, no clock: every call that depends on time takes `now`
in milliseconds, so the daemon owns the timers and tests own the time.

## Model

`Incoming` is what a sender asks for (`replaces_id`, app, summary, body, `Urgency` low/normal/critical,
actions as key/label pairs, `Expire`, hints as a typed map of bool/int/text). `Expire` follows
`expire_timeout`: `Default` (-1), `Never` (0), `After(ms)`; `Expire::from_wire` converts. `CloseReason`
has the codes of `NotificationClosed`: expired 1, dismissed 2, closed by call 3, undefined 4.

## Store

`NotificationStore::open(path, bound)` loads the file if there is one. Every change is written
before the call returns.

- `notify(incoming, now)` gives `Posted { id, replaced, toast }`. `replaces_id` of an active
  notification replaces it in place (same id, same position, expiry time starts again); an unknown or
  closed id makes a new notification.
- `close(id, reason, now)` gives `Some(Closed)` once, `None` when not active.
- `expire_due(now)` closes what is due with `Expired`; `next_deadline()` tells the daemon when to wake.
- `active()`, `toasts()` (active and not held), `history()` (all entries, oldest first), `clear_history()`, `forget(id)` (one closed entry; `false` for an active or unknown one).
- `set_dnd(on)` / `dnd()`.

## Expiry

Low and normal with `Default` live 5 s, unless they carry actions: then, as critical, they wait for an answer
or a dismissal (owner, 2026-12-18: a visible button always works). `Never` never expires. `Default` on critical never expires;
`After(ms)` is honoured for any urgency, so a sender that asks for a timeout gets it.

## Do-not-disturb

While on, a new notification of low or normal urgency is recorded and active but marked held: `Posted::toast` is false and
`toasts()` leaves it out. Turning it off does not pop up what was held. Critical is the exception (owner decision 2026-12-15, 24.20): it is never held, it toasts and is
recorded as usual.

## History file

`<state>/notify/history.json` (`UserPaths::notify_history_file`): `schemaVersion` 1, `nextId`, `dnd`
and `entries`; an entry is the notification, `held`, and `closed` (`reason`, `at`) or null while active.
It is written to `history.json.tmp` and renamed. Active entries stay active after a restart and
ids continue from `nextId`. A corrupt file or a newer `schemaVersion` is an error and the file is not
touched.

The bound is `DEFAULT_HISTORY_BOUND` = 200 entries, active and closed together (about 200 KB, rewritten whole on
each change). Over it the oldest closed entry goes first, and the oldest active one only when all are active.
