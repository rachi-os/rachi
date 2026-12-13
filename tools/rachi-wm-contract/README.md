# rachi-wm-contract

Runs the cases of `rachi_wm::contract` (`CASES`) against niri through the bridge: the same cases that
pass on `MemCompositor` and on the fake niri socket, now on the real `wm.niri`. **Test-only**: it is in no
package and no image (not in `files.toml`); the VM test (M8 T16) copies it in with `rachi-niri-bridge`.

## Use

```
rachi-wm-contract --list                       # the names of the cases, one per line
rachi-wm-contract                              # run on the niri of $NIRI_SOCKET, windows made by alacritty
rachi-wm-contract --fake <rachi-fake-niri>     # run on a fake niri process (dry run, no niri needed)
rachi-wm-contract ... --skip <case>            # report a case as skipped and do not run it (repeatable)
```

Output: one JSON object per case, `{"name", "status": "passed" | "skipped" | "failed", "message"}`.
Exit 0 when no case failed, 1 otherwise (2 for a bad command line).

The bridge is started by `BridgeCompositor::start` (`$RACHI_NIRI_BRIDGE`, else `rachi-niri-bridge` beside this
program) and reads the niri socket from `$NIRI_SOCKET`.

## Cases and caps

The cases are `rachi_wm::contract::CASES` (13: reads and events, caps branches, `move_floating_moves_a_floating_window`, `column_actions_arrange_tiled_windows`, session, version; the list is in `crates/rachi-wm/README.md`). Which caps a case expects comes from the fixture: the real niri one expects what `rachi_wm::bridge::CAPS` declares (`wm.window_actions`, `wm.outputs_config`). On real niri a tile out of view has no position, so the column-actions case focuses a window once and rereads, and it lists every window it saw when it fails.

## Adding a compositor

A second compositor adds a fixture here (how a client window opens and closes there, how long to wait for it) and a flag to choose it; the cases do not change. It must pass every case with the caps it declares.

## VM scenario

`wm_contract_niri` (`crates/rachi-vmtest/tests/wm.rs`, the live image with a 3D-accelerated display) waits up to 180 s for niri, copies this tool and the bridge to `/usr/local/bin`, runs it as the session user with no `--skip` and wants exit 0.

## Fixtures

- `RealNiriFixture`: `alacritty --class <app_id>` as the session user; the window is found when the
  compositor lists it with that app id (timeout 15 s). The fixture reads `windows()` and does not subscribe,
  because a second event subscription replaces the first and would starve the case that waits for the event.
  Never run it on a developer's host; the VM does.
- `FakeProcessFixture` (`--fake`): starts `rachi-fake-niri <socket>`, starts the bridge with `NIRI_SOCKET`
  pointing at it, and makes windows with `spawn <app_id>` lines on the fake's stdin.

## Licence

`rachi-fake-niri` is in `rachi-niri-bridge` (GPL, feature `testing`). This tool is MIT and talks to it only as
a process, so it never links the GPL crate (`rachi-dev deps` enforces it).

## Check

`cargo nextest run -p rachi-wm-contract`. The tests build `rachi-fake-niri` and `rachi-niri-bridge` with cargo
when they are not beside the test's binary (a binary of another package is not `CARGO_BIN_EXE_*` here).
