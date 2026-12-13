# agentctl

The command line of agentctl; see [the workspace](../README.md). Every command takes `--json`
(one JSON document on stdout; an error is the envelope of `rachi-agent`).

## `agentctl migrate ccswitch [--dry-run] [--json]`

Copies the accounts of ccswitch into the agentctl store. Nothing of ccswitch is changed or removed.

- Source: `$CCSWITCH_HOME/data`, else `$XDG_DATA_HOME/ccswitch`, else `~/.local/share/ccswitch`.
- Target: the agentctl store (`AGENTCTL_HOME/data`, else `$XDG_DATA_HOME/agentctl`).
- The master key: `master.cred` is opened once with `pkexec systemd-creds decrypt` (a polkit
  dialog) and checked against ccswitch's `check.enc` before anything is written. The key's
  value goes to the key source (gnome-keyring); the file is not reused. Another key already in
  the key source with a store behind it is refused (`migrate.key_conflict`): decide which to keep.
  A `PLAIN` test credential is accepted only with `AGENTCTL_INSECURE_PLAIN_KEY=1`.
- Each account `<name>` becomes `claude-code/<name>`; its meta, the active account and the
  history (marked `"from": "ccswitch"`) move with it.
- Running it again changes nothing. An account that exists with another login is a `conflict`:
  left as it is, reported.
- `--dry-run` writes nothing, not even the key.

`--json`: `{dry_run, key: "stored"|"same", accounts: [{name, status: "migrated"|"unchanged"|"conflict"}],
active: {name, status: "none"|"set"|"unchanged"|"kept"}, history_added}`. No login, no key.

Exit codes: 0 done; 4 done, but some account is in conflict; 3 the key could not be opened
(`migrate.key_unavailable`); 2 `migrate.plain_key_refused`; 1 `migrate.no_source`,
`migrate.key_rejected`, `migrate.key_conflict`, store errors.
