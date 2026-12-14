# rachi-xkb

Reads the xkb data of the system as text, for `rachi kbd list|preview <layout>` and for the check of a layout
name in `rachi config validate`.

- `XkbData::new(dir)` — `dir` is `SystemPaths::xkb_dir()`; the crate has no path of its own.
- `list()` — the layouts and their variants from `rules/base.lst`.
- `check(&[LayoutRef])` — refuses the first layout or variant the data does not know (`XkbError`, whose text names it).
- `preview(&LayoutRef)` — every key of the alphanumeric block (`TLDE`, `AE01`..., ANSI geometry plus the ISO key):
  `{key, x, row, levels}`; `levels` are the labels of base, shift, then the levels of AltGr.

## Why not libxkbcommon

Both formats are small text files. Pure Rust keeps the build free of a C library and of `unsafe` (workspace rule),
and a test can read a fixture directory. The cost: only what a preview needs is understood. The `symbols` parser
follows `include "file(section)"` (depth 8, a missing file is skipped), reads the symbol list of each `key` and
ignores types, actions and modifiers; so a layout that depends on those (a layout with only dead-key actions) shows
the symbol names it has. Keysym names become characters through a small table (ASCII, punctuation, the Russian
letters, `Uxxxx`); an unknown name is shown as it is. A layout other than Latin or Cyrillic shows names until the
table grows.

## Tests

`tests/xkb.rs` reads `fixture/root/usr/share/X11/xkb` (us with an `intl` variant, de, ru), never the host's data.
