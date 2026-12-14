# rachi-osd-core

The `osd.*` topic of the shell (05.1: the OSD shows volume, brightness and keyboard layout events that
come over `rachi-ipc`): the events, their schema, the rate limit and a small service. `rachi-ipc` holds only
generic machinery (envelope, subscriptions), so the topic's own types live here, as `notify.*` types live in
`rachi-notifyd` and the launcher's in `rachi-launcherd`.

No daemon owns `osd.sock` yet and no real source of volume or brightness is in M9 (owner question 5):
whoever publishes owns the socket. `rachi osd emit` (debug builds, hidden from the help) is a test publisher.

## Topic

`osd.event` (service `osd`, socket `osd.sock`). The state, which a subscriber gets first (ADR-0033), is
`OsdState { volume, brightness, layout }`: the last event of each kind or `null`. An event is
`OsdEvent`, tagged by `type`:

| `type` | fields |
|---|---|
| `volume` | `level` 0 to 100 (whole percent, `Percent`), `muted`, `device` (optional) |
| `brightness` | `level` 0 to 100, `device` (optional) |
| `layout` | `name` (as in `input.toml`), `short` (the label shown) |

An event carries the whole new value, so no earlier event is needed to read it. A level above 100 does not
parse. The schemas are `topics::schemas()` (`rachi schema osd`); snapshot `osd_event_schema_snapshot`.

## Rate

01.6, "Только JSON-lines" (line 23): the server limits the rate of streamed data and merges identical values
(level streams up to 30 Hz). `Limiter` does it per kind (`volume`, `brightness`, `layout`):

- at most `Limits::per_second` events a second (default 30, window about 33 ms);
- an event inside the window of the last one sent is held; a later one replaces it, so the latest value wins
  and is sent when the window ends (`OsdPublisher::flush`, due after `next_due`);
- a value equal to the last one sent is dropped, and so is a held value that returns to it.

`OsdPublisher<Clock, Sink>` ties it together; time is injected (`Clock`; `SystemClock` in the machine), so
`osd_events_are_rate_limited_and_coalesced` runs on a fake clock. `IpcSink` remembers the event in
`OsdService` (the state) and publishes it through a `rachi-ipc` `Publisher`.
