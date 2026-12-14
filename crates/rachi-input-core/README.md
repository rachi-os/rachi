# rachi-input-core

The per-device keyboard rules of `input.toml` (19.2, «Раскладка на физическую клавиатуру»): the model,
validation, the JSON Schema (`rachi schema input`) and the match of an evdev device to its rule.

**Where the file lives is not decided** (owner question 8 of the M9 plan: system `/etc/rachi/input.toml`
for per-device rules, user `~/.config/rachi/input.toml` for the layout list, or two files of one schema
family). So the crate reads no path: the caller gives it the text, and `rachi-paths` has no entry for the
file yet.

## Model

The file may carry `schema = 1` (the version of its format; `rachi config validate` wants it in every file of
`/etc/rachi`). `rachi config validate` also checks each layout against the system's xkb data (`rachi-xkb`).

```toml
[[keyboard]]
match = { vendor = "046d", product = "c52b", phys = "usb-0000:00:14.0-2/input0" }  # phys is optional
layouts = ["us", "ru"]      # at least one, in switching order
variant = "intl"            # optional
options = ["caps:escape"]   # optional
```

`vendor` and `product` are a number or a hex string (`"046d"`, `"0x046d"`), 16 bits. Unknown keys are refused
at every level (`deny_unknown_fields`).

## Validation (`InputConfig::parse`)

- no two entries with the same match;
- entries sharing `vendor:product` must all carry `phys`, and differ by it;
- `layouts` is not empty; a layout and a variant match `[a-z][a-z0-9_-]{0,31}`, an option `group:name`
  (a light check, no xkb database); `phys` is not empty.

Every error names the entry: `keyboard[1] has the same match as keyboard[0]`.

## Matching

`InputConfig::match_device(&DeviceKey)`: the entry with the device's exact `phys` wins; else the entry of
the same `vendor:product` without `phys`; else `None` (the default layout).

## Layout switch (`ChordSwitch`)

`Alt+Shift` in either order, left or right keys. `ChordSwitch::feed(KeyEvent)` returns
`Some(ChordAction::SwitchLayout)` once per chord, **when the first key of the chord is released** (so a
chord that grows into `Alt+Shift+Tab` can still be refused). Auto-repeat repeats a press that is counted
already and changes nothing. A key other than Alt/Shift pressed while a modifier is down blocks the chord
until every modifier is up; after a fire the machine is blocked the same way, which is the reset.

## Per-device layouts (`DeviceLayouts`)

`add_device(DeviceId, &DeviceKey)` takes the layouts of the matching entry (`match_device`), else the
default layout; the device starts on its first one and becomes active. `switch` cycles inside that device's
own list; `activate` makes the device that typed the active one; `remove_device` drops its state and, if it
was the active one, the default returns. The default layout is given by the caller.

## Privacy

Key codes of ordinary keys never enter the crate: `KeyCode::Other` has no payload, the machine keeps four
modifier bits and a phase, no history. `Debug` prints `Other` and the modifier bits only. The crate has no
`log`/`tracing` dependency and no I/O.
