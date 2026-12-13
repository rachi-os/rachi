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
