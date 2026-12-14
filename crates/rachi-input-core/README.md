# rachi-input-core

The per-device keyboard rules of `input.toml` (19.2, «Раскладка на физическую клавиатуру»): the model,
validation, the JSON Schema (`rachi schema input`) and the match of an evdev device to its rule.

**Where the file lives is not decided** (owner question 8 of the M9 plan: system `/etc/rachi/input.toml`
for per-device rules, user `~/.config/rachi/input.toml` for the layout list, or two files of one schema
family). So the crate reads no path: the caller gives it the text, and `rachi-paths` has no entry for the
file yet.

## Model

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
