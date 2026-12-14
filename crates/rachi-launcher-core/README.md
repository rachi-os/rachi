# rachi-launcher-core

The pure core of `rachi-launcherd` (05.1): prefix modes, the provider trait, ranking with frecency and
the merge of providers. No IPC, no async runtime, no clock: calls that depend on time take `now_ms`.

## Modes

`Query::parse(raw)` trims the text; a leading prefix character selects the mode and is cut off (05.1,
"Лаунчер и меню — одно"). No prefix is `Mode::Default`: every provider that lists `Default` answers.

| Prefix | Mode | Rows |
|---|---|---|
| none | `Default` | apps, actions, files, windows at once |
| `>` | `Commands` | actions |
| `/` | `Files` | files |
| `=` | `Calculator` | calculation |
| `@` | `Windows` | windows |
| `#` | `Packages` | packages |
| `:` | `Emoji` | emoji |

## Providers

`Provider` has `name()`, `modes()` and a synchronous `query(&Query) -> Result<Vec<Item>, ProviderError>`.
`Item` is `kind`, `title`, `subtitle`, `icon_name`, `action_id`; `action_id` is stable and is also the
frecency key. A slow provider is not made async here: the daemon (T25) runs each provider on its own
worker, drops answers of a query a newer one replaced, ranks each answer with `rank_items` as it
arrives, and reports a provider that misses its deadline as `ProviderError::Unavailable`.

`search(query, providers, frecency, now_ms)` asks the providers that serve the mode, ranks the union
and returns `SearchOutcome { items (at most 50), failures }`. A failing provider adds a
`ProviderFailure` and the rows of the others stay.

## Ranking

`score = quality + min(1.5, 0.5 * ln(1 + frecency))`, quality: prefix 3, word start 2, substring 1,
none 0 (case-insensitive, on the title; an empty text counts as a prefix hit). Frecency alone can lift
a substring hit above an unused word-start hit, never above an unused prefix hit. Equal scores go by
title, then `action_id`.

## Frecency

`FrecencyStore::open(path, bound)` (path: `UserPaths::launcher_frecency_file()`, i.e.
`~/.local/state/rachi/launcher/frecency.json`). Per `action_id`: a count and the time of the last use.
`score = count * 0.5^(age / 7 days)`; a clock that went back counts as age 0. `record_use` writes the
file (JSON with `schemaVersion`, temp file and rename) before it returns. The bound is 500
(`DEFAULT_FRECENCY_BOUND`); a new id at the bound evicts the id with the lowest current score. A corrupt
or newer file is an error, not a silent reset.
