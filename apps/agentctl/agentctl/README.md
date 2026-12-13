# agentctl

The command line of agentctl; see [the workspace](../README.md). Every command takes `--json`
(one JSON document on stdout; an error is the envelope of `rachi-agent`, `{"error": {code, id,
message, details}}`, and its `code` is the exit code). Without `--json` the result is text on
stdout and an error is a line on stderr. A line the parser refuses is `input.invalid` (2).

The accounts commands take `--provider <id>` (default and only one: `claude-code`; another
value is `input.invalid`). They need `HOME`; without it every command but `schema` is
`input.invalid`. Files: `AGENTCTL_HOME` puts everything under one folder, else the XDG
directories (see `agentctl-core`).

## The key and the network

- The master key comes from the key source: the Secret Service (gnome-keyring), or the plain
  file `<data>/master.key` with `AGENTCTL_INSECURE_PLAIN_KEY=1` (tests, development).
  No key or no store is `store.not_initialized` (1; its message says to run `agentctl init` or
  `agentctl migrate ccswitch`); a wrong key is `store.bad_key` (1). The store is created by
  `init` or `migrate ccswitch`.
- Limits and the subscription are read from `https://api.anthropic.com/api/oauth/{usage,profile}`
  over HTTPS (`ureq`, rustls). `AGENTCTL_ANTHROPIC_URL` replaces the base URL (tests use a local
  server). A failed or refused request is no command failure: it is the account's `usageStatus`
  in the status (`sign-in expired or revoked`, `no connection: ...`).
- The daemon (task T13) brings the real plan runner, login renewer and compositor windows; a
  one-shot command has none of them and notifications go to stderr.

## `agentctl providers`

The adapters and their capabilities. `--json`: `{providers: [{id, caps: {login, usage, refresh,
activate_file, activate_env}}]}`. Exit 0.

## `agentctl init`

Creates the store and a new random master key in the key source, plus the key check. Safe to
repeat: an initialized store whose key verifies prints "already initialized" and exits 0. A
store whose key does not verify, or has no key in the key source, is `store.bad_key` (1); a key
is never overwritten. A key left by an interrupted `init` is reused. `--json`:
`{initialized: true, created: bool}`. Exit 0.

## `agentctl list [--provider <id>]`

The saved accounts; reads the store's notes only (no key, no network, an uninitialized store is
an empty list). `--json`: `{active, accounts: [{name, active, email, plan, disabled}]}`. Exit 0.

## `agentctl add <name> [--replace]`

Saves the login Claude Code uses now as `name`, makes it active and reads its limits once.
The same login under another name is `input.invalid` (2); so is another login under a taken
name unless `--replace`. No login in Claude Code's files is `provider.not_signed_in` (1).
`--json`: the status (below). Exit 0.

## `agentctl remove <name>`

Deletes the account. An unknown name is `store.not_found` (2). `--json`: the status. Exit 0.

## `agentctl use <name>`

Makes the account the live login: only the login is swapped in Claude Code's files, the rest
of them stays. An unknown name is `store.not_found` (2). `--json`: the status. Exit 0.

## `agentctl status [--provider <id>]`

The accounts with their limits and subscription; refreshes the limits first (an account is
probed at most once a minute). `--json`: `{version, initialized, locked, active, unknownLogin,
accounts: [{name, active, email, plan, org, limits: [{kind, label, used (0..1), resetsAtMs,
aged}], limitsAt, stale, usageStatus, expiresAt, loginValidUntil, loginExpired, renewedAt,
disabled, subscription: {...}, exhausted}], config, waiting, resumeQueue, history, updatedAt}`.
No token is ever in it. Exit 0.

## `agentctl config [key [value]]`

No key lists the policy, a key shows one setting, a key and a value changes it (`policy.toml`;
nothing is written when the value is invalid). Needs no key and no store. An unknown key or a
bad value is `input.invalid` (2). `--json`: `{config: {...}}` for the list,
`{key, value, config}` for one setting.

## `agentctl run <provider>/<account> -- <command>`

Starts the command under an account without touching the live login. Claude Code activates
through its files only, so this is `module.unsupported` (6; details `module`
`provider.claude-code`, `cap` `activate_env`). A target that is not `<provider>/<account>`,
an unknown provider, or no command after `--` is `input.invalid` (2).

## `agentctl share --for dev`

Meant to hand the dev session its own tokens, never a copy of the main login (spec 10.1, 21.2).
Issuing a dev token needs `claude setup-token` (an interactive sign-in) and the share store of
dev mode (21), which does not exist yet, so after checking its arguments the command is
`module.unsupported` (6; details `module` `provider.claude-code`, `cap` `dev_token`). A missing
`--for` or a target other than `dev` is `input.invalid` (2).

## `agentctl schema errors`

Every exit code and every error id of the core, the store, the keys, the migration, the
providers and the service, with the fields of their `details`: the `rachi-agent` document.
Exit 0.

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
