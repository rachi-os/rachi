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
| `github` | `GithubReleases`: `ReleaseSource` over the GitHub REST API (base URL injectable) |
| `source_hasher` | `HttpSourceHasher`: `SourceHasher` that hashes the bytes behind a source address |

Tests run against a local `TcpListener`; nothing in the tests reaches a real host.

## Licence

MIT OR Apache-2.0.
