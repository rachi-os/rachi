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
| `content_filter` | `ContentFilter` (tag substrings, exact tags, name words from `Filter`), `is_vertical` |
| `imaging` | `sniff`, `hamming`, the `Imaging` trait and `Magick` (the `magick` subprocess, 120 s timeout; missing tool is `wallpaper.image_unusable`) |
| `stores` | `[[store]]` blocks of `wall.toml` and the git-ignored `local/stores.toml`; `load_stores`, `get_store`, the built-in public store |
| `object_store` | The `local/` layout: `object_paths` (`objects/<2 hex>/<sha>.*`), `has_object`, `list_object_hashes`, `referenced_hashes`, `unreferenced_objects`, `Index` (`index.json`), `read_state`/`write_state` (`state.json`) |
| `names` | readable names: `transliterate`, `words_of`, `subject_words`, `build_name`, `validate_name` |
| `entries` | inbox entries (`list_entries`, `find_entry`, `write_entry`, `list_json`, `list_text`) |
| `library` | `local/library` hard links: `rebuild` (links, removes stale files, warns on copy fallback), `listing` |
| `sets` | `build_set` (writes `local/sets/<name>.json`), `gc` (`dry_run`, bytes), `rename` |
| `rejected` | `local/rejected.json`: `Record`, `add_record`, `load_records`, `Rejected` lookups (slug, sha, near hash), `read_names` |
| `add` | `add_entry` (`maint add`): the licence, genre, size and id rules of a store, appends one block; `next_id`, `GENRES` |
| `bulk` | `add_all` (`maint add --all-inbox`): entries in no store, `--pick` spread round robin over genres |
| `queries` | `queries.toml`: `[[query]]` and `[[crawl]]` as `Query`, `load_queries` |
| `verify` | `verify_licences`, and `run` (`Checks`): the asked parts of `verify` for one store |
| `releases` | `verify --releases`: `ReleaseSource` (trait, the HTTP side is `rachi-wallpaper-net`), `check_releases`, `release_tag` |
| `sample` | `verify --sample`: `SourceHasher` (trait), a seeded sampler, `check_sample` (the seed repeats a run of this tool, not Python's choice) |
| `repos` | `repos.toml` of a user: `Repo`, `RepoBlock`, `parse`, `merge` (same `id` overrides named fields, new `id` is added), `load` (package file or the built-in entry, then the user's file) |
| `local_share` | `local_share`: sets and downloaded pictures of one repository, from its set files and the shared `objects/` folder |
| `report` | `VerifyReport`: JSON and text forms of `wall verify` and the exit decision (problems 4, unreachable sources 1) |

Error ids added here, never renamed: `net.unavailable` (code 1), `wallpaper.hash_mismatch` (code 1),
`wallpaper.finding` (code 4).

## Tests and goldens

`tests/fixtures/repo/` is a small wallpapers repository (every licence case, a few objects).
`tests/fixtures/make-goldens.sh <wallpapers clone>` runs the Python `wall` on a temporary copy of it (the `add` cases write to the private store of `stores-private.toml`) and writes
`tests/fixtures/goldens/*.json`; the clone is only read. It is not run in CI; the goldens are committed.
`tests/common` holds the harness (`golden_matches_python`) that compares them as JSON values.

## Licence

MIT OR Apache-2.0.
