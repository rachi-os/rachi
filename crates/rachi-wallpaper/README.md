# rachi-wallpaper

The offline core of the wallpaper engine (the Rust port of the Python tool `wall`). It never
touches the network; `rachi-wallpaper-net` does.

## What is inside

| Module | Holds |
|---|---|
| `error` | The error ids of the engine (`wallpaper.*`, `net.unavailable`) and constructors; the shared ids (`input.invalid`, `auth.required`) come from `rachi-agent` |
| `hash` | `sha256_file`: streaming SHA-256 as lower-case hex |
| `files` | `write_json_atomic` and `store_download`: write to `<name>.part`, then rename, so no reader sees a partial file |
| `sources` | `sources.toml`: `Image`, `SourcesFile` (read with comments kept, append one `[[image]]` block, `regenerated` for the round trip) |
| `licences` | The licence rules of `verify --licences` as data: `Finding`, `LicenceReport`, `check_licences` |
| `wall_config` | `wall.toml`: `Throttle` (hosts), `Filter` (built-in default word lists), `WallConfig` |
| `stores` | `[[store]]` blocks of `wall.toml` and the git-ignored `local/stores.toml`; `load_stores`, `get_store`, the built-in public store |
| `object_store` | The `local/` layout: `object_paths` (`objects/<2 hex>/<sha>.*`), `has_object`, `list_object_hashes`, `referenced_hashes`, `unreferenced_objects`, `Index` (`index.json`), `read_state`/`write_state` (`state.json`) |
| `rejected` | `local/rejected.json`: `Record`, `add_record`, `load_records`, `Rejected` lookups (slug, sha, near hash), `read_names` |
| `queries` | `queries.toml`: `[[query]]` and `[[crawl]]` as `Query`, `load_queries` |
| `verify` | `verify_licences`: a store's sources file checked with the store's `open_policy` |

Error ids added here, never renamed: `net.unavailable` (code 1), `wallpaper.hash_mismatch` (code 1),
`wallpaper.finding` (code 4).

## Licence

MIT OR Apache-2.0.
