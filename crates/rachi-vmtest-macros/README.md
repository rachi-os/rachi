# rachi-vmtest-macros

The `#[vmtest]` attribute of the VM scenarios ([rachi-vmtest](../rachi-vmtest/README.md) re-exports it): a scenario
written once runs once per value of the axis it declares.

```rust
#[vmtest(shell = [rachi, none])]
fn boots_to_session(shell: ShellKind) { … }
```

keeps the function and adds the tests `shell_rachi_boots_to_session` and `shell_none_boots_to_session`, each
`#[ignore]` like every VM scenario and each calling the function with its `rachi_vmtest::ShellKind`.
`scripts/ci-shards.py` reads the attribute from the source and wants each of those names in a shard.

Only the axis `shell` exists (`rachi`, `none`; ADR-0042): the firmware is the run's (`VMTEST_FIRMWARE`), and `wm` and
`fs` have one value each until v1.0. Another axis, an unknown or repeated value and an empty list are compile errors.

| File | What is in it |
|---|---|
| `src/lib.rs` | the attribute: reads its arguments and the function's name from the tokens |
| `src/expand.rs` | the tests it adds, as source text, and the rules of the axis |

No dependency: the tokens are read with `proc_macro` alone.

Check: `cargo nextest run -p rachi-vmtest-macros`; the attribute itself is used by
`crates/rachi-vmtest/tests/shell.rs`, so `cargo clippy --all-targets -p rachi-vmtest` compiles what it generates.
