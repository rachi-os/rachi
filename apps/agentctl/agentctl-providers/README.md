# agentctl-providers

The adapters, one feature per provider; see [the workspace](../README.md).

## `claude-code` (default feature)

`ClaudeCode::new(ClaudePaths)` or `ClaudeCode::from_env(&env, home)`. Paths
follow Claude Code: `<home>/.claude/.credentials.json` and
`<home>/.claude.json`; with `CLAUDE_CONFIG_DIR` set, both lie inside that
directory.

- `read_live`: `None` when no `claudeAiOauth.refreshToken` is there; otherwise
  the login `{claudeAiOauth, oauthAccount}`.
- `activate(login, Activation::File)`: swaps only `claudeAiOauth` and
  `oauthAccount`; every other key (mcpOAuth, projects, theme) stays. Both files
  are parsed before either is written: one that is not valid JSON or not an
  object is an error (`provider.unreadable_file`) and nothing is rewritten.
  Credentials are 0600, `.claude.json` keeps its mode; writes are atomic.
- `Activation::Env` is `module.unsupported` for now (a per-account
  `CLAUDE_CONFIG_DIR` is not built); `caps()` says `activate_file` only.
- `identity(login)`: uuid, email, name, org, plan (`Max 20x`, `Pro`, `Team`...
  from the tier, organisation type or subscription type), token expiry times.
  No network.
- `ClaudeCode::same_tokens(a, b)`: same access token, refresh token and expiry.

### `claude_code::profile`: subscription facts

No network and no date crate (`Moment` is a small UTC calendar type).

- `Snapshot::parse(payload)` reads `/api/oauth/profile`; `Snapshot::from_login(oauth, account)`
  reads the login files. `Snapshot::merge(&[Some(&old), Some(&new)])`: later wins field by
  field, an empty text never erases a filled one. `billing_label()`, `is_free()`.
- `ends(&snapshot, Period, &now)` gives an `Ending {at, kind, estimated}`: a running trial is
  exact (`EndKind::Trial`); a paid plan gets the next anniversary of its start under
  `Period::Monthly`/`Yearly` (day clamped to the month's end), `Renewal` or `Canceled`,
  always estimated; `Period::Off` and free plans give `Ending::NONE`. `now` is injected.
- The endpoint is a seam: `ProfileRequest::new(token)` is the GET (URL and headers),
  `ProfileFetch` sends it (any `Fn(&ProfileRequest) -> Result<Value, FetchError>` is one),
  `probe(token, &fetcher)` returns `Probe::Found(snapshot)` or `Probe::Failed {auth, error}`.
  The HTTP client is plugged in by the binary; `Debug` of a request hides the token.
