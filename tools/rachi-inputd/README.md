# rachi-inputd

The input daemon (19.2): a system service that gives each physical keyboard its own layout and tells the shell
which one is active. This stage does the layout switch (`Alt+Shift`, per device, `rachi-input-core`); remaps, snippets
and the rest of 19.2 come later.

## Pieces

| Module | Does |
|---|---|
| `device` | traits `InputSource` (device and key events, `grabs()`) and `VirtualKeyboard` (emit); `RawKey` (its `Debug` shows nothing); `NoKeyboard` |
| `keys` | the one place that reads a key code: evdev 56/100/42/54 become the four modifiers, everything else `Other` |
| `engine` | the loop: per-device `ChordSwitch`, `DeviceLayouts` from the rules, publishes the active layout when it changes |
| `layout_topic` | ipc service `input` (socket `SystemPaths::input_socket()`), topic `input.layout`: state `{name, short}` first, then events; the same answers a request |
| `settings` | `/etc/rachi/input.toml` (validated with `rachi-input-core`, written atomically) and the consent file |
| `service` | D-Bus `dev.rachios.Input1` at `/dev/rachios/Input1` on the system bus |
| `evdev` | the real source |

`input.layout` is the source of the layout for the bar and the OSD: `WmEvent` has no layout event and niri does not
declare `wm.keymap` (04.6, gap 2). A `wm.*` event is added only if the niri bridge can carry it.

## D-Bus and polkit

`Configure(text)` replaces `input.toml`; `SetConsent(granted)`; `GetConfig()`, `GetConsent()` read. The two that
change ask polkit `org.rachi.input.configure` (`auth_admin`, never kept) about the caller's bus name through
`rachi-dbus::Authority` before anything is written. A refusal is `auth.required`, exit code 3. A text that
`rachi-input-core` refuses is `input.invalid` and changes nothing.

## Consent

The daemon does nothing with keys until the consent is on (19.2: «включение — явное согласие в хабе»). The consent is a
file of its own, `SystemPaths::input_consent()`, which exists while it is given; the hub sets it through `SetConsent`.
It is not a key of `input.toml`: the rules say how keyboards are told apart, consent says whether keys are read, and
`input.toml` has `deny_unknown_fields`. Before consent no device is opened and the loop drops every key. Withdrawing
it makes the loop drop keys at once; the open devices are closed at the next restart.

## Privacy

No key code outside `keys`; `Other` carries nothing; `RawKey` and `ChordSwitch` print no codes; the library has no
`print`/`dbg`; the journal gets lines about devices (`vendor:product`) and layout names only. Tests
`privacy_no_marker_in_logs_state_or_stdio` (marker corpus through the fake source; checks journal, ipc state and
events, written files, debug text) and `the_library_prints_nothing`.

## The real devices and what is missing

`EvdevSource` needs no ioctl: identity and capabilities come from sysfs (`SystemPaths::input_class_dir()`), keys are
24-byte records read from `/dev/input/eventN` (64-bit layout). It scans every second, and only after consent. Not
done, because `rustix` offers ioctls only through `unsafe` and the workspace forbids it: `EVIOCGRAB` (so the source
does not grab, `grabs()` is false) and the uinput keyboard (`NoKeyboard`). Layout switching needs neither; remaps will.
Hot-plug is by rescan, not by udev. The VM scenarios `kit_input_layout_per_device` and `kit_input_remap` run the real
devices; no test here opens `/dev/input` or `/dev/uinput`.

`rachi-ipc` serves one user per socket, so the daemon takes `--user <uid>` of the session that reads `input.layout`;
how a system unit gets it, and so a unit file, is open.

## Check

`cargo nextest run -p rachi-inputd` (fakes, a private `dbus-daemon`).
