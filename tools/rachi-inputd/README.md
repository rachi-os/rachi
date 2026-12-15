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
| `uinput` | `UinputKeyboard`: the virtual keyboard (uinput through the `evdev` crate), tracks held keys, `release_all` |
| `evdev` | the real source (`evdev` crate: sysfs identity, grab, events) |

`input.layout` is the source of the layout for the bar and the OSD: `WmEvent` has no layout event and niri does not
declare `wm.keymap` (04.6, gap 2). A `wm.*` event is added only if the niri bridge can carry it.

## D-Bus and polkit

`Configure(text)` replaces `input.toml`; `SetConsent(granted)`; `GetConfig()`, `GetConsent()` read. The two that
change ask polkit `org.rachi.input.configure` (`auth_admin`, never kept) about the caller's bus name through
`rachi-dbus::Authority` before anything is written. A refusal is `auth.required`, exit code 3. A text that
`rachi-input-core` refuses is `input.invalid` and changes nothing.

A plugin service (`rachi-plugin@<id>.service` of the calling user) gets the action only when its manifest declares
`org.rachi.input.configure` under `permissions.polkit`: the authority is `rachi_plugin::polkit_gate::system_authority`
(ADR-0066), which refuses with `auth.required` (code 3, `details.plugin`, `details.right`) before polkit is asked and
journals the refusal in `/var/lib/rachi/plugin-denials/<uid>.json`. Tests: `tests/plugin_gate.rs` (the interface on
a private bus with the real `GetConnectionCredentials`).

## Consent

The daemon does nothing with keys until the consent is on (19.2: «включение — явное согласие в хабе»). The consent is a
file of its own, `SystemPaths::input_consent()`, which exists while it is given; the hub sets it through `SetConsent`.
It is not a key of `input.toml`: the rules say how keyboards are told apart, consent says whether keys are read, and
`input.toml` has `deny_unknown_fields`. Before consent no device is opened and the loop drops every key. Withdrawing
it makes the loop drop keys at once and the devices are released (see below).

## Privacy

No key code outside `keys`; `Other` carries nothing; `RawKey` and `ChordSwitch` print no codes; the library has no
`print`/`dbg`; the journal gets lines about devices (`vendor:product`) and layout names only. Tests
`privacy_no_marker_in_logs_state_or_stdio` (marker corpus through the fake source; checks journal, ipc state and
events, written files, debug text) and `the_library_prints_nothing`.

## The real devices

Raw-device access is the `evdev` crate (0.13.2, `Apache-2.0 OR MIT`, safe Rust over `nix`/`libc`, no C library,
no build script); our crates keep `unsafe` forbidden. `EvdevSource`: identity and capabilities from sysfs
(`SystemPaths::input_class_dir()`), events from `/dev/input/eventN`, only after consent, rescan every second
(no udev). With a virtual keyboard to type on (`/dev/uinput` opened at start), every keyboard is grabbed
(`EVIOCGRAB`), `grabs()` is true and the engine passes each key on through the `UinputKeyboard` (it also does so
in the 200 ms before the reader notices a withdrawn consent, so typing never stops). The reader polls the device
every 200 ms; when consent is withdrawn it ungrabs and stops (`Removed`), the engine releases the keys held on the
virtual keyboard (`release_all`). A keyboard that cannot be grabbed is left alone (a journal line): it keeps
working, without a layout switch. The daemon's own virtual keyboard is recognised by its name and never taken.
Without `/dev/uinput` the daemon does not grab at all (journal line) and `NoKeyboard` stands in: the layout
still switches, the keys reach the system as they are. Not forwarded: LEDs (Caps Lock) from the system to the
physical keyboard, non-key events of a grabbed node. The VM scenarios `kit_input_layout_per_device` and
`kit_input_remap` run the real devices; no test here opens `/dev/input` or `/dev/uinput`.

## The socket and the unit

`input.layout` is read-only and a layout name is not sensitive, so the socket is served to any local user:
`Options { peers: Peers::AnyLocal }` (`rachi-ipc`: directory 0755, socket 0666, any uid); the only request on the
service answers the state. There is no `--user`. The unit is `distributions/arch/packaging/input/rachi-inputd.service`
(`/usr/lib/systemd/system/`): `Type=dbus` on `dev.rachios.Input1`, one capability that only reads (`CAP_DAC_READ_SEARCH`, with `ProtectHome=read-only`: the manifest of a calling plugin lies in a home closed to others), no network, `ProtectSystem=strict`
with `ReadWritePaths` of `/etc/rachi`, `/var/lib/rachi`, `/run/rachi`, `DevicePolicy=closed` with `char-input` and
`/dev/uinput` only. **Not enabled by default**: no preset, no `enable` in the package. The hub enables it with
the consent: `systemctl enable --now rachi-inputd.service`, then `SetConsent(true)`; until consent the daemon
opens no device.

## Configure applies at once

`Settings::on_change` is called after each change of the rules or consent; `EvdevSource` sends
`SourceEvent::SettingsChanged` through its channel, so the loop wakes, takes the new rules and publishes the layout
without waiting for a key.

## Check

`cargo nextest run -p rachi-inputd` (fakes, a private `dbus-daemon`).
