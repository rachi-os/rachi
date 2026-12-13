# rachi-wallpaper-net

The network side of the wallpaper engine: the sources (Wallhaven, Pexels, GitHub), the throttle and
downloads. It is the only wallpaper crate that may reach the network; the offline logic stays in
`rachi-wallpaper`.

## What is inside

| Module | What |
|---|---|
| `clock` | `Clock` (monotonic, Unix time, sleep) so tests run without waiting |
| `throttle` | `Throttle`: interval per host (longest suffix match, jitter, `--slow` doubles), pause, rate-limit headers |
| `retry_after` | `parse_retry_after`: seconds or HTTP date, capped at 900 s |
| `quota` | the "download allowance used up" page marker and `quota.json` |
| `robots` | a minimal `robots.txt` reader (`User-agent`, `Allow`, `Disallow`, longest match) |
| `http` | `Http` over `ureq` (rustls with ring): user agent `rachi-wallpapers/<version> (+<repo url>)`, 30 s timeout, 60 MB download cap, backoff 10/30/90 s, `Retry-After`, per-run download cap, files through `.part` and sha256 |
| `github` | `GithubReleases`: release by tag with assets, digests and download URLs, `catalog.json` of the latest `set-YYYY.MM`, `ReleaseSource` (base URL injectable) |
| `token` | `TokenSource`/`TokenVault`, `TokenResolver` (keyring, then `gh auth token`; `remember` stores a `gh` token; none = `auth.required` 3), `SecretServiceVault` (`service=rachi-wallpapers`, `repo=<owner/name>`), `GhToken`; the token is never printed |
| `testing` (feature) | `FakeGithub` (local REST fake that records uploads and repo creation), `FakeTokenVault`, `FakeTokenSource`, `FakeWeb` (answers from a table, records calls), `FakeImaging` + `fake_image` (size and hash written in the bytes) |
| `fetch` | `Fetcher<Web, Imaging>`: `fetch_url`, `fetch_item`, `lookup` (index, no network) over the `Web` trait (`Http` is the real one) and `Imaging`; download, sniff, `--atleast` (`check_size`), sha256, duplicate by sha256 and by average hash (distance 5), rejected and already-known lookups, tag/word/vertical filter before the image request, previews into the object store, `<sha>.json` sidecar, inbox entry with `also_from`; `FetchResult` rows for `--json` |
| `source_hasher` | `HttpSourceHasher`: `SourceHasher` that hashes the bytes behind a source address |
| `sources` | pure parsers, no network: `classify_url`, `item_key`/`url_key`/`normalise_url`, Wallhaven (`WallhavenSearch` URL builder, detail, search), Pexels (`PexelsKey` from `PEXELS_API_KEY`, none = `auth.required` 3; photo, search), zastavok (page, listing, slug), Pinterest (pin page), `parse_direct` (an image address), `PageScan` (the hand-written HTML scanner). Fixtures in `tests/fixtures/sources` are hand-written with made-up values |

Tests run against a local `TcpListener`; nothing in the tests reaches a real host.

## Licence

MIT OR Apache-2.0.
