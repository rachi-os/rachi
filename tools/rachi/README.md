# rachi

The command line of RachiOS: inspects the system and changes it inside transactions. Wiring
only; the logic lives in the `rachi-*` crates so that other front ends share it.

## What is inside

| Command | Does | Exit codes | Root | Changes |
|---|---|---|---|---|
| `rachi state` | describes the system: versions, hardware, how it was installed, how it starts (`boot`: `uefi` or `bios` with the capabilities of that layout, `null` on a machine the installer did not set up), the root, failed units (`rachi-state`) | 0, 2 | no | nothing |
| `rachi doctor [--fix] [--dry-run]` | runs the checks of `rachi-doctor` and prints the findings, the worst first; `--fix` also applies the repairs marked automatic and lists under `fixed` what is gone afterwards | 0, 2, 3, 4 | only `--fix` | nothing; `--fix` settles an interrupted rollback and completes a decided commit; `--fix --dry-run` repairs nothing |
| `rachi snap list` | lists the snapshots of every configuration, oldest first, with `pinned` and `good` (taken of a system that had started and was found sound); `started_from` is the snapshot the running system was started from and why | 0, 1, 2 | no | nothing |
| `rachi snap pin <id> [--dry-run]` | keeps a snapshot (`root/12`) until it is unpinned; `changed` is false when it was pinned already | 0, 2, 3, 5 | yes | a mark of the snapshot |
| `rachi snap unpin <id> [--dry-run]` | takes the mark away | 0, 2, 3, 5 | yes | the same |
| `rachi snap cancel [--reboot] [--dry-run]` | leaves the snapshot the system was started from: gives the usual system its tries back, so that the next start is one of it; without this a system that fell back would start from the snapshot for ever | 0, 1, 2, 3 | yes | the counter on the boot partition; `--reboot` restarts |
| `rachi snap confirm [--reboot] [--dry-run]` | makes the snapshot the system was started from the usual system, as a rollback does (`rachi-snap`, "Rolling the root back"): the replaced root is kept as a backup, the kernel image is built from the snapshot, the counter is put back. `changed` is false when that was done and only the restart is missing | 0, 1, 2, 3 | yes | the root of the next start, the boot partition; `--reboot` restarts |
| `rachi tx begin [--who user\|agent\|app] [--description <text>] [--home] [--dry-run]` | opens a transaction (`rachi-tx`) | 0, 1, 2, 3, 5, 6 | yes | a pre snapshot of the root (and of the home directories), then the state file |
| `rachi tx commit [--dry-run]` | checks the configuration as `rachi config validate` does, then keeps the open transaction | 0, 1, 2, 3, 4, 5 | yes | the post snapshots; removes the state file |
| `rachi tx rollback [<id>] [--dry-run]` | takes back the open transaction, or a closed one by its id; prints `outcome`: `applied` or `needs_reboot` | 0, 1, 2, 3, 5 | yes | the root (and the home directories) return to the pre snapshot; removes the state file |
| `rachi tx list` | lists the transactions the snapshots remember and the open one; `state` is `open`, `committed` (its changes are in the root), `rolled_back` (they are not: rolled back while open, or committed and taken out by a later rollback) or `unknown` (committed once, and the record of the rollbacks cannot tell the rest) | 0, 1, 2 | no | nothing |
| `rachi config get <key>` | prints a key, a table or a whole file as the layers give it (`rachi-config`) | 0, 1, 2, 4 | no | nothing |
| `rachi config set <key> <value> [--dry-run]` | sets a key after checking the result | 0, 1, 2 | no | the user's layer |
| `rachi config validate` | checks the user's layer and the `schema` field of the machine's files | 0, 1, 2, 4 | no | nothing |
| `rachi config diff` | lists where the user's layer differs from the defaults | 0, 1, 2, 4 | no | nothing |
| `rachi config reset [<key>] [--dry-run]` | drops a key, a file or the whole user's layer | 0, 1, 2 | no | the user's layer |
| `rachi pkg search <query> [--via <id>]` | searches every enabled source; a source that could not answer is named under `unavailable` and the others stand | 0, 2, 6 | no | nothing |
| `rachi pkg info <package> [--via <id>]` | describes a package as each source knows it | 0, 2, 6 | no | nothing |
| `rachi pkg list [--via <id>]` | lists the packages that were asked for, not their dependencies | 0, 2, 6 | no | nothing |
| `rachi pkg diff` | compares the manifest (`~/.config/rachi/packages.toml`) with the system | 0, 2, 4 | no | nothing |
| `rachi pkg install <package>… [--via <id>] [--version <v>] [--set <key>=<value>] [--dry-run]` | installs, then writes the manifest. Without `--via` the source is the first by priority that has the package. `--image` is another name of `--version`, for `oci` | 0, 1, 2, 3, 4, 6 | asked through polkit for system packages | the packages, the manifest, the record of what was applied; system packages inside a transaction |
| `rachi pkg remove <package>… [--via <id>] [--dry-run]` | removes, then writes the manifest | 0, 1, 2, 3, 4, 6 | the same | the same |
| `rachi pkg update [--via <id>] [--dry-run]` | updates everything the sources have installed | 0, 1, 2, 3, 4, 6 | the same | the packages |
| `rachi pkg sync [--prune] [--dry-run]` | brings the system to the manifest and never writes it; the second run does nothing. `--prune` also removes what was installed from the manifest and left it since, never what was installed past `rachi` | 0, 1, 2, 3, 4 | the same | the packages, the record |
| `rachi module list [--kind <kind>]` | lists every installed module (`rachi-module`): address, the list that enables it (`system`, `user`, both or `no`), capabilities, the findings of its manifest; then the modules an enabled list names that are not installed, the files that are no manifest, and the findings over the whole set. Sorted by address. Findings do not change the exit code: telling them is `doctor`'s job. Without a home directory only the system's list is read, and the output says so (`user_list_read`) | 0, 2, 4 | no | nothing |
| `rachi module info <kind>.<id>` | prints the manifest of one module, the lists that enable it, its findings (own and over the set), the installed modules that require it and the ones it conflicts with (declared on either side). An address that is not `<kind>.<id>` is `input.invalid`, one nobody installed is `module.not_installed` | 0, 2, 4 | no | nothing |
| `rachi module enable <kind>.<id> [--dry-run]` | enables a module with the requirements that are not enabled yet (the plan of `rachi-module`: they come first, the module last) and prints the steps; a module that is enabled already gives no steps, so repeating it changes nothing. A `pkg` module goes into the user's list, every other kind into the system's. Nothing starts or stops a service | 0, 1, 2, 3 | the system's list only | the user's list (`~/.config/rachi/modules.toml`, no transaction) or the system's (`/etc/rachi/modules.toml`; guarded like `tx begin`, joins the open transaction) |
| `rachi module disable <kind>.<id> [--dry-run]` | disables one module and prints the step; its data stays. It refuses a module that another enabled module requires (`module.required_by`) and a protected one (`module.protected`): it never takes dependants down with it | 0, 1, 2, 3 | the system's list only | the same lists |
| `rachi adopt [--dry-run] [--undo [--from-snapshot]] [--repository <dir>]` | reads the machine (`adopt-plan`: `os-release`, root file system, LUKS, boot loader, snapper, display manager, packages) and plans turning an Arch system someone else installed into RachiOS in place. `--dry-run` prints the plan: packages to install, files to replace, user configuration to set aside, the snapshot, the ordered steps and the table of guarantees. `--json` prints the `AdoptPlan`. Without `--dry-run` it asks for root, then applies the plan (`adopt-apply`: snapshot, record, user configuration set aside, packages, session, defaults, services, `install.toml` with `mode = "adopted"`) and prints the path of the record and the steps done (`{record, steps_done}`). `--repository <dir>` adds a local package repository without signature checks, for offline use and tests only. A system that cannot be adopted is an error with its own id (below). `--undo` is root: it takes the latest record back (`adopt-apply` `undo`: services disabled, links and laid files removed, exactly the added packages removed in one call, recorded files restored with mode and owner, `install.toml` removed or restored, user configs moved back where their place is free), journals the step `undo` in the same record (so a second `adopt` is allowed again), then checks the machine against the record (`verify`: package names and versions, explicit packages, bytes/mode/owner of every recorded file) and prints `{record, method, reversed, left, reboot_required}`. It takes the lock of the system once a record is found; an undo that was cut off is finished by running it again. `--from-snapshot` (only with `--undo`) rolls our own btrfs snapshot of the root back for the next start (`reboot_required: true`, no check before the restart); a snapper snapshot or a run without one is refused. `--undo` cannot be combined with `--dry-run` or `--repository` | 0, 1, 2, 3, 6 | not for `--dry-run`; yes otherwise | nothing for `--dry-run` (the tests prove the tree is the same before and after); otherwise the whole record in `/var/lib/rachi/adopt/<stamp>/` is what undo works from |
| `rachi layout set <scrolling\|tiling\|floating> [--workspace <id>] [--dry-run]` | asks `rachi-layoutd` (socket `layout.sock`) to set the mode of a workspace (by default the active one) and prints it with the previous one; windows already on the workspace converge to the mode; `tiling` is code 6 only when the compositor lacks `wm.window_actions` (tiling is made of the column actions); the modes and the window geometry are what the VM scenario `layout_modes` checks; an unknown workspace is `input.invalid`; no daemon is `internal.error` | 0, 2, 6 | no | the mode of the workspace; nothing with `--dry-run` |
| `rachi layout get [--workspace <id>]` | prints the mode of a workspace | 0, 2 | no | nothing |
| `rachi layout list` | lists the mode of every workspace | 0, 2 | no | nothing |
| `rachi layout next [--workspace <id>] [--dry-run]` | the next mode in the cycle scrolling, tiling, floating, scrolling; a mode the daemon refuses with code 6 is skipped and named under `skipped` | 0, 2 | no | the mode of the workspace; nothing with `--dry-run` |
| `rachi wm list` | lists the installed compositors (`rachi-module`, kind `wm`) and the default one: `{default, wms: [{id, address, path, contract, caps, default}]}`. Before v1.0 one entry, `niri`; the format does not change when there are more. The same as `rachi module list --kind wm`, in the shape of the group | 0, 2 | no | nothing |
| `rachi wm info <wm>` | the contract version and the caps of one compositor, from its manifest. `<wm>` is `niri` or `wm.niri`; a name nobody knows is `input.invalid`, `hyprland` is `module.deferred` (after v1.0), a known one nobody installed is `module.not_installed` | 0, 2, 6 | no | nothing |
| `rachi wm caps` | the caps of the compositor the session runs: `{wm, contract, caps, source}`. `source` is `daemon` when `rachi-wmd` (socket `wm.sock`) answers, `registry` (the manifest of the default compositor) when it does not or when `--root` moves the system | 0, 2 | no | nothing |
| `rachi wm state` | the outputs, workspaces and windows of the running session, asked of `rachi-wmd`: `{wm, contract, workspaces, windows, outputs}` (the types of the `wm.*` topics). No daemon is `internal.error` (as `rachi layout`); `--root` is `input.invalid` | 0, 1, 2 | no | nothing |
| `rachi wm set-default <wm> [--dry-run]` | makes the compositor the one the session starts: writes `wm = "<id>"` to `/etc/rachi/greeter.toml` (spec 22.1; the file is edited in place, a missing one is made), guarded like `module enable` and joining the open transaction. `changed` is false when the file said so already. The refusals of `info` for the name, and root first: `--dry-run` gives the same refusals | 0, 2, 3, 4, 6 | yes | `/etc/rachi/greeter.toml`; nothing with `--dry-run` |
| `rachi wallpaper repo verify [<store>] [--licences] [--releases] [--sample <n>] [--seed <s>] [--clone <dir>]` | the checks of `wall verify` on a local clone of a wallpaper repository (the current directory by default): `--licences` checks every entry against the policy of the store (`rachi-wallpaper`). Forbidden entries are findings, code 4, and the data still holds the report (`licences`, `ok`). `--releases` and `--sample` need the network reader of `rachi-wallpaper-net`, which does not exist yet: they end with `net.unavailable`, code 1. No check flag, or an unknown store, is `input.invalid`. `--clone`, not `--root`: the debug build's global `--root` is the system root | 0, 1, 2, 4 | no | nothing |
| `rachi wallpaper repo list` | the repositories you follow: `{repos: [{id, url, kind, enabled, mirror, sets, images, downloaded, downloaded_share, auth}]}`. The list is the system `repos.toml` of the `rachi-wallpapers` package (`/usr/share/rachi/wallpapers/repos.toml` through `rachi-paths`; without the package, the one built-in entry `public` = `rachi-os/rachi-wallpapers`) with the user's `~/.config/rachi/wallpapers/repos.toml` merged over it: a block with a known `id` changes only the fields it names, a new `id` is added after (and needs `url`; `kind` defaults to `public`, `enabled` to `true`; unknown keys, a bad id or a url that is not `owner/name` are `input.invalid`). `sets`, `images` and `downloaded` come from the set files `~/.local/share/rachi/wallpapers/repos/<id>/sets/*.json` (`images[].sha256`) and the originals `~/.local/share/rachi/wallpapers/objects/<sha256>.<ext>`; no network. `auth` is `n/a` for a public repository, for a private one `ok` when a token resolves (environment, keyring, `gh auth token`) and `missing` otherwise; the token is never printed. `RACHI_NO_KEYRING=1` switches the keyring off (tests) | 0, 2 | no | nothing |
| `rachi wallpaper repo add <owner/name\|url> [--id <name>] [--private] [--dry-run]` | follows another repository of the same layout: `{id, url, kind, added, dry_run}`. Reads `catalog.json` of its newest `set-YYYY.MM` release over the GitHub API (`RACHI_GITHUB_API` replaces the address in tests) and checks it: an object with an `images` list of objects that each have a text `id` and `sha256` (the shape `set build` writes); no set release, no `catalog.json` or another shape is `input.invalid`. `id` defaults to the repository name in lower case. `--private` needs a token (environment, keyring, `gh auth token`) and is `auth.required` before anything is read or written; it is never printed or stored. A repository already followed (same `owner/name`, any id) is left alone, `added: false`; the same `id` for another repository is `input.invalid`. Appends a block to `~/.config/rachi/wallpapers/repos.toml`, keeping the comments and blocks of the file. `--dry-run` checks and writes nothing | 0, 1, 2, 3 | no | nothing |
| `rachi wallpaper repo remove <id> [--purge] [--dry-run]` | stops following: `{id, action, purged, dry_run}`. A repository the `rachi-wallpapers` package ships is disabled (`enabled = false` in the user file; `action: disabled`), a repository of the user's file is removed (`removed`), one already disabled is `unchanged`; an unknown `id` is `input.invalid`. Downloaded originals and set files stay. `--purge` also deletes the originals no other followed repository's sets refer to (`purged` lists their sha256; the rule of `maint gc`, limited to what this repository held) and the set files of this repository. `--dry-run` writes and deletes nothing | 0, 2 | no | nothing |
| `rachi wallpaper repo sync [<id>] [--sets <set>...] [--originals] [--dry-run]` | downloads what the followed repositories hold into the local store: `{dry_run, repos: [{id, sets, previews, originals, present, missing, hash_mismatches, would_download}]}`. For each enabled repository (or the one named; an unknown `id` is `input.invalid`) it reads the newest `set-YYYY.MM` release (or the `--sets` given) over the GitHub API (`RACHI_GITHUB_API` replaces the address in tests), writes its `catalog.json` as the set file `~/.local/share/rachi/wallpapers/repos/<id>/sets/<set>.json`, then fetches the screen previews `<sha256>.screen.webp` into `~/.cache/rachi/wallpapers/` and, with `--originals`, the originals `<sha256>.<ext>` into the shared `~/.local/share/rachi/wallpapers/objects/` (both from the releases `objects-<first hex digit>`; the `mirror` of the repository is asked first, then the source). A file already there, whichever repository brought it, is never fetched again (`present`); one neither side holds is `missing`. An original must hash to its name and a preview to the digest GitHub reports for the asset; a file that differs is thrown away (no half file is left), the other files are still fetched and the run ends with `wallpaper.hash_mismatch` (1, `details.path`, `expected`, `actual` of the first). A private repository (and its mirror) is read with the token (environment, keyring, `gh auth token`; `auth.required` without one), never printed. Requests to GitHub are spaced by 0.25 s. `--dry-run` reads the releases and lists the file names that would be downloaded, writes nothing | 0, 1, 2, 3 | no | `~/.local/share/rachi/wallpapers/`, `~/.cache/rachi/wallpapers/` |
| `rachi wallpaper maint inbox` | lists the inbox entries of a wallpapers clone (`wall list`): `{entries: [{source, name, slug, title, author, licence, width, height, sha256}]}`. Every `maint` command takes `--clone <dir>` (the current directory by default); a directory with neither `wall.toml` nor `sources.toml` is not a wallpapers clone: `input.invalid` | 0, 2 | no | nothing |
| `rachi wallpaper maint library` | rebuilds `local/library` (hard links by genre and readable name, stale ones removed): `{path, files, linked, removed, warnings}` | 0, 2 | no | `local/library` |
| `rachi wallpaper maint gc [--dry-run]` | deletes the objects no entry and no set refers to: `{objects, bytes, deleted}`; with `--dry-run` it only reports them | 0, 2 | no | `local/objects`, `local/library` |
| `rachi wallpaper maint rename <name> <new>` | gives an inbox entry another readable name, moves its folder, repoints the index: `{old, new}`. An unknown entry, a bad or taken new name is `input.invalid` | 0, 2 | no | `local/inbox`, `local/index.json`, `local/library` |
| `rachi wallpaper maint set-build <name> [--sources <file>]` | writes `local/sets/<name>.json` from the sources file (`sources.toml` by default), copies nothing: `{path, images, present}`. A set name outside lowercase letters, digits and `. _ -` is `input.invalid` | 0, 2 | no | `local/sets` |
| `rachi wallpaper maint reject <names...> [--from-file <file>] [--reason <text>] [--dry-run]` | moves inbox entries to `local/rejected/`, records them in `local/rejected.json` (time from the clock, `YYYY-MM-DDTHH:MM:SSZ`), rebuilds the library: `{rejected, unknown, dry_run}`. Unknown names are reported and skipped; no name at all, or an unreadable file, is `input.invalid`. `--dry-run` writes nothing | 0, 2 | no | `local/inbox`, `local/rejected`, `local/rejected.json`, `local/index.json`, `local/library` |
| `rachi wallpaper maint add <slug> --genre <genre> [--licence <id>] [--permission-date <date>] [--owner-exception <date>] [--author <name>] [--title <text>] [--id <id>] [--base] [--store <name>] [--dry-run]` | writes one `[[image]]` block at the end of the store's sources file (`wall add`): `{id, store, licence, author, sha256, entry, dry_run}`. Metadata comes from the inbox sidecar. The public store (`licences = "open"`) refuses an unknown licence (unless `--owner-exception`), a genre outside the list and an image under 3840x2160; a private store with `licences = "any"` takes anything. A missing entry, a bad date or genre, both `--licence` and `--permission-date`, no author, a duplicate sha256 or id: `input.invalid`. `--dry-run` writes nothing Bulk form: `maint add --all-inbox [--pick <N> --spread genres] [--licence <id>] [--owner-exception <date>] [--store <name>] [--dry-run]` adds every inbox entry that is in no store, each in its own genre; `--pick N --spread genres` takes N, round robin across the genres in `inbox` order; a failing entry is reported and skipped: `{store, candidates, picked, added, failed: [{name, error}], dry_run}`; it takes no slug and no `--genre`; `--pick` and `--spread genres` go together | 0, 2 | no | the store's sources file |
| `rachi wallpaper maint review` | writes `local/review.html`, a grid of previews of the inbox by source (relative thumbnail paths, escaped text): `{path, images}` | 0, 2 | no | `local/review.html` |
| `rachi wallpaper maint fetch <urls...> [--force] [--atleast <WxH>] [--slow] [--max-downloads <n>]` | downloads the pictures behind addresses (Wallhaven, Pexels, Zastavok, Pinterest, a direct image) into the inbox, then rebuilds `local/library` (`wall fetch`): `{results: [{status, url, source, slug, page_url, name, sha256, reason, error, code}], notes}`; `status` is `new`, `skipped` or `failed`. Needs `magick` and the network, throttled by the clone's `wall.toml` (`--slow` doubles every interval; `--max-downloads` caps the images of the run, 200 by default). The exit code is the biggest `code` among the failed results, so a run of new and skipped results is 0, a failed address is 1 (`net.unavailable`) or 2 (`input.invalid`); `Pexels` without `PEXELS_API_KEY` fails its address with 3. A bad `--atleast` is `input.invalid` before anything is requested. The test-only `RACHI_WALLHAVEN_API` and `RACHI_PEXELS_API` replace the API addresses | 0, 1, 2 | no | `local/inbox`, `local/objects`, `local/index.json`, `local/library` |
| `rachi wallpaper maint search wallhaven <query> [--atleast <WxH>] [--ratios <r>] [--sorting <order>] [--limit <n>] [--anime] [--no-general] [--slow] [--max-downloads <n>]` | searches Wallhaven (safe-for-work only), looks at the first `--limit` results (10 by default, at most 6 result pages) and fetches each like `fetch`; same output and exit code. A result the index or the rejections already know is `skipped` without a request. An unreachable search page ends the command with `net.unavailable`, not a row | 0, 1, 2 | no | as `fetch` |
| `rachi wallpaper maint search pexels <query> [--limit <n>] [--slow] [--max-downloads <n>]` | the same for Pexels (landscape, large); needs `PEXELS_API_KEY`, without it `auth.required` | 0, 2, 3 | no | as `fetch` |
| `rachi wallpaper maint crawl zastavok <url> [--limit <n>] [--atleast <WxH>] [--genre <genre>] [--slow] [--max-downloads <n>]` | follows a zastavok.net category or listing page to its picture pages (up to 10 listing pages, the `rel="next"` link or the numbered pages) and fetches each like `fetch` (`wall crawl`); same output and exit code as `fetch` (0 when every page is new or skipped, 1 or 2 for the worst failed one). `robots.txt` of the host is read first: a disallowed category or listing page ends the command with `net.unavailable` before anything else is requested, a disallowed picture page is a `failed` row and is never requested. Requests keep the `zastavok.net` interval of the clone's `wall.toml` (3 s unless it says otherwise; `--slow` doubles it). `--limit` (10; 0 requests nothing) counts the pages followed: one the index or the rejections know is `skipped` and does not count; `--atleast` also leaves out listing links that name a smaller size. `--genre` names the entries. The address of another host is `input.invalid`; the library is rebuilt at the end. The test-only `RACHI_ZASTAVOK_BASE` replaces `https://zastavok.net` with a local address | 0, 1, 2 | no | as `fetch` |
| `rachi wallpaper maint pull [--genre <g>] [--source <s>] [--limit <n>] [--again] [--dry-run] [--queries <file>] [--slow] [--max-downloads <n>]` | runs the searches of `queries.toml` (the clone's, or `--queries`) like `search` does, one genre or source at a time if asked (`wall pull`): `{genres: {<genre>: {new, skipped, failed}}, notes, review}`, a row has an `id` (`<source>/<slug>`; a query that could not run has its key `<genre>/<source>/<q>`). Looks at up to 8 times a query's `limit` of candidates until `limit` are new; `--limit` lowers every limit. Progress is `local/state.json` (`queries.<key>.done`, `failed.<id>`): a finished query is not run again without `--again`, a failed picture is retried by the next `--again`. `--dry-run` reads only the search pages and lists what would be fetched, writing nothing (the state included). A real run ends by rebuilding `local/library` and writing `local/review.html` (`review`). Pexels queries without `PEXELS_API_KEY` are a note, not a failure. A `[[crawl]]` entry runs the same crawl as `maint crawl zastavok` (its `limit` counts new pictures; `atleast` and `genre` as given), a disallowed or unreachable category is a failed row with its key. The exit code is 1 when something failed and nothing new came, else 0; no matching query or no queries file is `input.invalid`. The test-only `RACHI_WALLHAVEN_API`, `RACHI_PEXELS_API` and `RACHI_ZASTAVOK_BASE` replace the addresses | 0, 1, 2 | no | `local/inbox`, `local/objects`, `local/index.json`, `local/state.json`, `local/library`, `local/review.html` |
| `rachi wallpaper maint publish [--store <name>] [--dry-run]` | uploads the files of the `sources.toml` entries whose object is in `local/objects` (the original, then its `.screen.webp`; withdrawn and repeated hashes once or never) to the releases `objects-<first hex digit>` through `gh` (`GH_TOKEN` is given to the `gh` child process only, never printed): a missing release is created with `--latest=false`, an asset that is already there is never overwritten, uploads are spaced by 1.0 s (`[throttle.hosts] gh-upload` in `wall.toml` changes it). The local original is hashed first. The releases are read over REST (`RACHI_GITHUB_API` replaces the address in tests). `--dry-run` reads and writes nothing: `{dry_run, releases_to_create, upload, skip, not_local}`. The maintainer guard resolves the write token before anything is read or written: `GH_TOKEN`/`GITHUB_TOKEN`, then the keyring (Secret Service, entry `service=rachi-wallpapers`, `repo=<owner/name>`), then `gh auth token`; `--dry-run` asks for none and does not touch the keyring; `RACHI_NO_KEYRING=1` switches the keyring off (tests). The token is never printed | 0, 1, 2, 3 | no | releases of the repository on GitHub |
| `rachi schema errors\|state\|doctor\|snap\|tx\|config\|modules\|packages\|adopt\|layout\|layouts\|wallpaper\|wm` | prints a JSON Schema: the exit codes and every error id with the fields of its `details`, or what the command prints (for `adopt` the plan and the ids with their details, for `tx` the state file too, for `config` every configuration file, for `modules` the manifest, `list`, `info`, the findings over the set and the plan of `enable`/`disable`; `layout` what the layout commands print, `layouts` the file `layouts.toml`, which `config validate` also checks; `wm` the keys of `wm.toml` the generator of the compositor's configuration reads and what the `wm` commands print) | 0, 2 | no | nothing |

`rachi pkg` is a client of `rachi-pkgd`. It connects to the daemon of the session; where there is none (root, a system
without a session) it starts `rachi-pkgd` from its own directory on a private socket for this one command. The steps of
a change go to standard error, a line each. In a terminal, without `--json`, `pkttyagent` is started for the time of the
command, so that polkit can ask for the password there; without a terminal nobody is asked, and a step that needs a
confirmation is `auth.required` (3) unless a rule of polkit allows it. Ctrl-C asks the operation to stop and waits for
its answer, which says what was left; a second one leaves at once and the daemon goes on. `--root` is refused: the
daemon works on the running system. Never run yet: the password in a terminal, and root against the real helper.

All take `--json`. Under `--dry-run` a command changes nothing and gives the same refusals.

On btrfs only root reads the snapshots (snapper's configuration is root's): there `rachi tx
list` as a normal user is `auth.required` (3), and `rachi doctor` as a normal user reports the
checks that read snapshots as `doctor.check_failed` instead of findings. The boot partition is
closed to a normal user too: the check of the boot loader's configuration is one
`doctor.check_failed` for them. The table above gives the codes the contract test reaches, on
snapshots in memory.

What stands behind a code:

| Code | Command | Id, or what the data says |
|---|---|---|
| 1 | `tx begin` | `tx.busy`: a transaction is open; `tx.open`: one was left open by a crash or a reboot |
| 1 | `tx commit`, `tx rollback` | `tx.none`: no transaction is open |
| 1 | `tx begin`, `tx commit`, `tx rollback` | `system.busy`: another `rachi` is changing the system; `system.reboot_pending`: a rollback waits for its reboot |
| 1 | `module enable`, `module disable` | `module.conflict`, `module.has_findings`, `module.requires_cycle`, `module.required_by`, `module.protected`: the refusals of the plan, passed on; `tx.open`, `system.busy`, `system.reboot_pending` for a change of the system's list; `internal.error` when a user module has no home directory to keep its list in |
| 1 | any | `internal.error`: the snapshots cannot be read, the user's configuration has no place (neither `HOME` nor `XDG_CONFIG_HOME`, and the local user database names no home for the user) |
| 2 | any | `input.invalid`: an unknown flag, a missing argument, a value outside the list, `--root` without `--fs mem` |
| 2 | `config get`, `config set`, `config reset` | `config.unknown_key` |
| 2 | `module info`, `module enable`, `module disable` | `module.not_installed`: no installed manifest declares it; `input.invalid`: not a `<kind>.<id>`; for `enable` and `disable` also root changing a user module (below) |
| 1 | `snap confirm` | `snapshot.not_started`: the system was not started from a snapshot; `rollback.refused`, `system.busy` |
| 1 | `snap cancel` | `internal.error`: the system does not say where its boot partition is |
| 2 | `snap pin`, `snap unpin` | `snapshot.unknown`: no such snapshot; `input.invalid`: not a `<config>/<key>` |
| 2 | `wallpaper maint` (every command) | `input.invalid`: the directory is not a wallpapers clone (no `wall.toml`, no `sources.toml`); an entry name that does not exist; a bad name; `reject` with no name; `add` with a refused licence, genre, size or date; `fetch` and `search` with a bad `--atleast`; `pull` with no queries file or no query left after `--genre` and `--source` |
| 2 | `tx rollback` | `tx.unknown`: no transaction with this id; `input.invalid`: not an id at all |
| 3 | `wallpaper maint search pexels` | `auth.required`: `PEXELS_API_KEY` is not set |
| 3 | `wallpaper maint publish` without `--dry-run` | `auth.required`: no write token in the environment, the keyring or `gh auth token`; nothing was read or written |
| 3 | `wallpaper repo sync` | `auth.required`: a private repository and no token in the environment, the keyring or `gh auth token` |
| 3 | `adopt` without `--dry-run`, `adopt --undo`, `tx begin`, `tx commit`, `tx rollback`, `doctor --fix`, `snap pin`, `snap unpin`, `snap cancel`, `snap confirm` | `auth.required`: not root |
| 3 | `module enable`, `module disable` | `auth.required` with `details.action` `org.rachi.module.manage`: the plan changes the system's list and the caller is not root (the polkit way comes with the helper) |
| 1 | `wallpaper maint search wallhaven`, `wallpaper maint search pexels` | `net.unavailable`: a result page cannot be read |
| 1 | `wallpaper maint pull` | no error: the report, when a query or a download failed and nothing new came (`net.unavailable`) |
| 1 | `wallpaper maint publish` | `net.unavailable`: a release cannot be read, or `gh` cannot be run or failed; `wallpaper.hash_mismatch`: a local original does not hash to its name, or an asset already in a release has another digest (nothing is overwritten) |
| 1 | `wallpaper repo sync` | `net.unavailable`: a release or a file cannot be read; `wallpaper.hash_mismatch`: a downloaded file does not match its sha256 and was thrown away |
| 4 | `wallpaper repo verify` | no error: the report, with a forbidden licence, a differing digest or a differing hash (`wallpaper.finding`); `ok` is `false` |
| 4 | `doctor` | no error: the report, with a finding that is a warning or worse |
| 4 | `config validate`, `config diff` | no error: the issues, the differences |
| 4 | `module list`, `module info` | `module.config_invalid`: a `modules.toml` cannot be read; it is left as it is |
| 4 | `config get`, `config diff`, `tx commit` | `config.invalid`: the user's file cannot be trusted; the transaction stays open |
| 5 | `tx begin`, `tx commit`, `tx rollback`, `snap pin`, `snap unpin` | `system.snapshot_boot`: the system is booted from a snapshot |
| 1 | `wallpaper repo verify` | `net.unavailable`: `--releases` or `--sample` without the network reader (`rachi-wallpaper-net` is not built yet) |
| 1 | `adopt`, `adopt --dry-run` | `adopt.already_rachios`: the install record is there, or `ID=rachios`; the machine is in a state the command cannot start from, so 1 as `tx.busy`, not 2 |
| 6 | `adopt`, `adopt --dry-run` | `adopt.nixos`, `adopt.cachyos_waits`, `adopt.unsupported_distribution`: the system is known and cannot be adopted, retrying will not help (ADR-0031); `details.reason` says why |
| 1 | `adopt` | `adopt.interrupted`: the latest record is of a run that did not finish and was not undone (`details.record`); `adopt.step_failed`: a step failed (`details.step`, `record`, `cause`), the record is kept; `adopt.no_record`: `--undo` with no run recorded; `adopt.undo_failed`: a reversal failed, e.g. the package manager refuses to remove the added packages (`details.record`, `cause`, `packages`), the record is intact and `--undo` can be run again; `adopt.undo_incomplete`: the undo finished but `verify` found differences (`details.record`, `differences`). 1, not 5: that code is the snapshot boot (ADR-0031), and both are states the command cannot go on from |
| 6 | `adopt --undo --from-snapshot` | `adopt.snapshot_undo_unavailable`: the record has no snapshot of ours to go back to (`details.reason`); the undo from the record stays |
| 6 | `layout set tiling` | `module.unsupported`: the compositor behind the daemon lacks `wm.window_actions`, which the tiling mode is built from |
| 6 | `tx begin --home` | `module.unsupported`: the home directories are not snapshotted on this system |
| 1 | `wm state` | `internal.error`: `rachi-wmd` is not running (no socket, no session) |
| 2 | `wm info`, `wm set-default` | `input.invalid`: not a compositor of RachiOS; `module.not_installed` for `info`: its manifest is not installed. `wm caps` gives `module.not_installed` when no daemon runs and the default compositor has no manifest |
| 3 | `wm set-default` | `auth.required`: not root (the polkit way comes with the helper) |
| 4 | `wm set-default` | `module.config_invalid`: `/etc/rachi/greeter.toml` cannot be read; it is left as it is |
| 6 | `wm info`, `wm set-default` | `module.deferred`: `hyprland` comes after v1.0 (ADR-0030) |
| 6 | `pkg …` | `module.deferred`: the skeleton of milestone M5; the arguments are parsed and nothing else happens |

The table lists what `tests/contract.rs` proves.

## The contract

- Under `--json` stdout is exactly one JSON document: the data on success, the envelope
  `{"error":{code,id,message,details}}` on failure, and the process exits with `error.code`.
  The codes, the envelope and the schemas come from `rachi-agent`.
- An error id is declared in the crate that raises it; `src/errors.rs` gathers them into the
  catalogue that `rachi schema errors` prints. Ids are added, never renamed.
- The output does not depend on the locale. `rachi state` leaves out what identifies the
  machine or its people.
- A key is `<file>.<path>`, as in `snapshots.snapboot.home`. A key nobody knows is
  `config.unknown_key`, a value the schema refuses is `input.invalid`: both exit code 2.
  `config validate` and `config diff` that find something print their data and exit with 4;
  a user file that cannot be trusted refuses `get` and `diff` with `config.invalid` (4).
- `rachi config` works on the layer of the user who runs it and needs no privileges.
- A command that changes the system needs root (`auth.required`, 3) and holds the lock of the
  system while it works: a second one at the same moment is refused with `system.busy` (1).
  A second `tx begin` while a transaction is open is `tx.busy` (1); after a crash or a reboot
  the transaction left open is `tx.open` (1) for everything but `tx commit` and `tx rollback`.
- `rachi module enable|disable` change the list of the user who runs them: a user module (kind `pkg`)
  without root, in `~/.config/rachi/modules.toml`; run as root it is refused (`input.invalid`, say to
  run it without `sudo`), because root's list is almost never what was meant. A module of any other
  kind changes the system's list and needs root. A plan that has both kinds is refused for each
  caller, one way or the other. `--dry-run` gives the refusals that depend on the plan and on who
  runs it, but takes no lock and does not look at the state of the transactions.
- `--dry-run` of `tx begin|commit|rollback` gives the same refusals as the command, takes no
  snapshot, no lock and writes nothing; what it prints has `dry_run: true` and `null` (or an
  empty list) where the result would be.
- `tx commit` validates the configuration layer of the user who runs it, which under `sudo` is
  root's, and the machine's files.
- A command line the parser refuses (an unknown flag, a missing argument, a value outside the
  list, no subcommand) is invalid input like any other: `input.invalid` (2) in the envelope
  under `--json`, the parser's text and usage on stderr without it. `--help` and `--version`
  are code 0. This is `rachi_agent::parse`.
- Code 2 is a name or a value nobody knows; code 6 is a known one this system cannot give:
  `tx begin --who nobody` against `tx begin --home` where the homes are not snapshotted.

## Tests

A debug build has a hidden global flag `--root <dir>`: the system paths then hang off that
directory, so a test describes a system in a temporary one. A release build does not have the
flag. The user's layer follows `XDG_CONFIG_HOME`, which the tests point into the same place.
With `--root` alone the commands `rachi state` asks of the system (`findmnt`, `systemctl`,
`lspci`) are still the host's own, so those tests assert on what comes from files and only
compare the rest; with `--fs mem` as well (below) nothing is asked of the host.

Where the user's layer is: `XDG_CONFIG_HOME`, else `HOME`, else the home directory the local user
database (`/etc/passwd`) names for the effective user, so `rachi tx commit` and `rachi config`
work from a system service, which has no `HOME`. The database is read as a file: a user it does
not list (systemd-homed, a directory service, `DynamicUser=`) still needs `HOME` or
`XDG_CONFIG_HOME`.

`--root` moves files only. `rachi tx` and `rachi doctor` would still ask the machine's own
snapshot tool and services, so with `--root` they also want the second hidden flag of a debug
build, `--fs mem` (`src/sandbox.rs`), and refuse with `input.invalid` without it:

- snapshots are `MemSnapshotFs`, kept between two runs in `<root>/sandbox/snapshots.json`;
- no command of the machine is run: a reading command is answered with the content of
  `<root>/sandbox/replies/<program>`, a changing one is an error;
- `<root>/sandbox/boot-id`, when present, is the id of the boot (a test "reboots" by writing it);
- `--euid <uid>` (needs `--fs`) is the uid the permission checks see.

`tests/common` builds such a system. `tests/contract.rs` is the table of exit codes: a row for
every code every subcommand can give in such a system, each refusal one `error` object with
an id of the catalogue. The subcommands are read from the binary's help, so a new one without
rows fails the test, and so does a row of the table above whose codes differ. `tests/tx.rs` runs the full circle on it, the refusals,
`--dry-run`, and eight `tx begin` at once of which exactly one may win; `tests/module.rs` the modules (snapshots of JSON and text for an empty system, several modules, broken files, an enabled module that is not installed; the refusals; no home directory; `enable` and `disable` on both lists, with root and without, the file byte for byte, `--dry-run`, the open transaction); `tests/doctor.rs` the
clean system, a transaction left open by another boot, and the two repairs of `--fix`.

## Check

```
cargo test -p rachi
```

The snapshots of `schema errors`, `schema state`, `schema config`, `schema tx`, `schema
doctor` and `schema modules` are in `tests/snapshots`:
a renamed or lost id or field shows up in review.
