# rachi-config

RachiOS's own configuration files: the shipped defaults under the user's layer, with a schema
per file. Configuration of applications is not here. It is what `rachi config` runs.

## What is inside

| Part | For |
|---|---|
| `Config` | the configuration of one user on one system: `get`, `set`, `reset`, `diff`, `validate` |
| `Entry`, `Applied`, `Change`, `Difference`, `Issue`, `Layer` | what those return; all have a JSON Schema |
| `Snapshots` | the first file, `snapshots.toml`, with `snapboot.home = "rw" \| "overlay"` |
| `Power`, `IdleTimeouts` | `power.toml`, the user's idle file (not the system file `/etc/rachi/power.toml` of `rachi-powerd`, 16.2): tables `ac` and `battery`, each with `lock_s` (300), `screen_off_s` (330), `sleep_s` (0); seconds of idle time, `0` = never; keys `power.ac.lock_s` … `power.battery.sleep_s`; `Config::power()` reads it |
| `Ui` | `ui.toml` (spec 05.5), keys at the top of the file: `effects = "auto" \| "full" \| "reduced" \| "none"` (default `auto`), `motion = "normal" \| "reduced" \| "none"` (`normal`), `tempo = "quick" \| "standard" \| "calm"` (`standard`; `Tempo::multiplier()` is 0.6, 1, 1.5), `theme_transition = "crossfade" \| "reveal" \| "wipe" \| "instant"` (`crossfade`); the keys are `ui.effects`, `ui.motion`, `ui.tempo`, `ui.theme_transition` |
| `Bar`, `Look`, `Edit`, `Lanes`, `Resolved`, `Warning` | `bar.toml` (spec 05.10): the look keys `preset` (`fixed`, `floating`, `islands` default, `blobs`, `island-launcher`, `morph-island`, `rail`), `position`, `size`, `islands` (`small` default, `one`: one central island, D-007; only the `islands` archetype reads it, the others ignore it with a warning), `notifications` (where a notification pops, T63: `center` default, through the central island; `island`, out of the notifications island; `cards`, under the bar at the end side; an archetype without islands uses `cards`, with a warning when `island` was asked), `background`, `opacity`, `autoHide`, `inset`, `radius`, `segmentGap`, `scale`; `edits`, the lanes' diff over the base; `monitor.<connector>.edits`, one monitor's own diff. The file is the user's layer and holds only what changed, never a set of modules. `edits` is a list of `{op = "add" \| "move", id, lane, after}` and `{op = "remove", id}`, replayed in order over the base's `Lanes` (`Lanes::standard()`); a place is given as `after` another module (not an index), so a module a later base adds stays in the user's bar and an edit whose module is gone does nothing. `Config::bar()` reads the bar (defaults under the user's layer); `Config::push_bar_edit(monitor, edit, dry_run)` appends one edit to `edits` or `monitor.<connector>.edits` and writes the file back through `set` (atomic, comments kept); `Lanes::anchor(lane, index, skipping)` is the `after` module that puts a module at `index` of a lane. `Bar::resolve(base, monitor)` gives the look and lanes with the monitor's edits on top, and a `Warning` for each setting the archetype cannot honour (ignored, not an error): `inset`, `radius` on `fixed`; `segmentGap` on `fixed`, `floating`, `island-launcher`, `morph-island`; a `top`/`bottom` position on `rail` (`start` is used); `background` and `opacity` on `islands` (black capsules, D-007); `background = "glass"` on every archetype (blur under the bar is not made yet, `clear` is used); an `opacity` outside 0 to 1 (0.9 is used). An edit the shell would not draw (a module `Lanes::home_of` does not know, or one that would leave the lane or the island of its module: `Lanes::misplaced`) is left out of the lanes and gets a `Warning` whose key is its place in its list (`bar.edits[2]`, `bar.monitor.<connector>.edits[0]`), so the lanes `resolve` gives over the standard base can always be drawn; `Bar::undrawn(base)` lists those warnings for the whole file, every monitor included, and `Config::bar_file()` is the path of the user's layer. `Lanes::standard()` is the modules of the shell by the names it gives them, lane by lane in the order of the islands (`workspaces`; `notifications`; `agentsUsage`, `agentsReset`; `media`, `clock`, `date`, `timer`, `bars`; `microphone`, `layout`, `network`, `volume`, `battery`); `Lanes::home_of(id)` is the lane and the island of a module (`Home`), and `Lanes::misplaced()` the first module the shell could not draw where the lanes put it (`Misplaced`: unknown, in another lane, among the modules of another island), which `rachi bar module` refuses |
| `Wm`, `Bind`, `Action`, `Arg`, `Chord`, `Input`, `Touchpad` | `wm.toml` (ADR-0068, spec 08.2): `gaps`, `borders` (no default: the compositor's own), `blur` (`false`), `input.touchpad.tap` and `natural_scroll` (both `true`), and `bind`, the binds by chord (93 by default, shipped as `src/wm-default-binds.toml`). A bind is exactly one of `action` (a closed list, `Action::takes()` says what its `arg` is) and `command` (program and arguments, no shell line), unless `off`; also `title`, `repeat` (`true`), `locked`, `cooldown_ms`. A chord is `Super`, `Ctrl`, `Alt`, `Shift` in any order and a key last; `Chord` equals across spellings and `Display` is canonical (`Super+Ctrl+Alt+Shift+key`); `Mod` is refused. `Wm::binds()` is the binds that are on by canonical chord, `Wm::layered(text)` the defaults under the user's text, checked. `Config::wm()` reads it; `set_bind`, `unset_bind` (writes `off = true`), `reset_bind` write one `[bind."<chord>"]` table of the user's file in place |
| `file_schemas()`, `known_keys()` | the schema of every file and every key that can be set |
| `ids`, `ERRORS`, `invalid(issues)` | the error ids `config.unknown_key` (exit code 2) and `config.invalid` (exit code 4) for a binary's catalogue; `invalid` is the refusal of an operation that needs a valid configuration, such as the commit of a transaction |

## Rules

- A key is `<file>.<path>`: `snapshots.snapboot.home`. `get` also reads a table
  (`snapshots.snapboot`) or a whole file (`snapshots`); `set` takes one value.
- The defaults are the `Default` of the file's type, so every key has one. No defaults file is
  read from the system yet. The user's layer is `<name>.toml` in the user's configuration
  directory and holds only what was set; a layer that becomes empty is removed.
- A table that is empty in the defaults (`bar.monitor`) is a map: any name below it is a key, with no default.
- `bind` of `wm.toml` is a map **with** defaults (the other maps have none): the names below it are known, and a user's entry replaces the default entry of the same chord **whole**, in any spelling of the chord; nothing of the default stays. Two spellings of one chord in the user's file are a finding of `validate`.
- `set` checks the result against the file's type before writing. A key nobody knows is
  `config.unknown_key`; a value the type refuses is `input.invalid`; both are exit code 2 and
  write nothing. A string key takes the value as typed, any other key reads it as TOML.
- With `dry_run` `set` and `reset` return what would change and write nothing.
- `validate` returns findings instead of failing: a user file that is not TOML, a key that is
  not known, a value the type refuses, and for every TOML file of the machine's configuration
  directory a missing or malformed top-level `schema` number.
- `get` and `diff` refuse a user file whose values cannot be trusted with `config.invalid`.
  `set` repairs a wrong value; `reset` without a key removes even a file that is not TOML.
- No output carries a path of the user's directory: a file is named by its layer and file name.
- Writing replaces the file by rename. `set` and `reset` edit the user's text in place
  (`toml_edit`): comments, order and spelling of everything else stay. A key that is new goes
  after what is there. `reset` of a key also drops a table it leaves empty, unless a comment
  stands over that table; a file left with nothing in it is removed, and `reset` of a whole
  file removes the file with its comments.

## Check

```
cargo test -p rachi-config
```

The tests work in a temporary directory; two of them are property tests (`set` then `get`,
`diff` after `reset`). The file schemas are a snapshot in `tests/snapshots`.
