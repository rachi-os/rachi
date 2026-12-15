# rachi-plugin-gate-probe

A service on the system bus for the VM scenario `plugin_permission_denied`
(`crates/rachi-vmtest/tests/plugin.rs`). Test-only: it is never part of a release image, the
scenario puts it into the guest.

## Why it exists

A plugin service may use only the polkit actions its manifest declares (ADR-0041). The check is
`rachi_plugin::polkit_gate::GatedAuthority`, and no daemon of the system has it in front of polkit
yet. This program is that privileged side for the scenario, built from the real parts:

- the bus names the process of the caller (`rachi_dbus::callers::BusCallers`);
- the control group of that process names the plugin (`rachi_plugin::identity::ProcResolver`);
- the allowlist comes from the manifests of the installed plugins (`rachi_plugin::admission`);
- a caller that passes the gate is asked about at the real polkit (`SystemAuthority`).

## What is inside

`src/main.rs`: the bus name `dev.rachios.TestPlugin1`, the object `/dev/rachios/TestPlugin1` and
one method, `Act`. It asks for the action `org.rachi.test.plugin` about the caller and answers
`acted`, or refuses with the error envelope (`auth.required`, code 3). A refusal of the gate is
written to the denials file, which `rachi doctor` reads.

```
rachi-plugin-gate-probe <plugins-dir> <receipts-dir> <denials-file>
```

It needs the right to own its name on the system bus and the polkit action; the scenario writes
both files into the guest.

## How to check

`cargo clippy -p rachi-plugin-gate-probe -- -D warnings`. It has no tests of its own: the gate is
tested in `crates/rachi-plugin`, and the program runs in the VM scenario
(`scripts/vmtest-live.sh <image.iso> <dir> plugin_permission_denied`).
