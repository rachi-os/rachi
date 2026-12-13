# rachi-wallpaper

The offline core of the wallpaper engine (the Rust port of the Python tool `wall`). It never
touches the network; `rachi-wallpaper-net` does.

## What is inside

| Module | Holds |
|---|---|
| `error` | The error ids of the engine (`wallpaper.*`, `net.unavailable`) and constructors; the shared ids (`input.invalid`, `auth.required`) come from `rachi-agent` |
| `hash` | `sha256_file`: streaming SHA-256 as lower-case hex |
| `files` | `write_json_atomic` and `store_download`: write to `<name>.part`, then rename, so no reader sees a partial file |

Error ids added here, never renamed: `net.unavailable` (code 1), `wallpaper.hash_mismatch` (code 1),
`wallpaper.finding` (code 4).

## Licence

MIT OR Apache-2.0.
