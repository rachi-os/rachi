# agentctl-core

What every provider shares; see [the workspace](../README.md).

## `crypto`

AES-256-GCM blobs for the account store.

- `Key`: the 32-byte master key. `Key::generate()` reads the OS random source;
  the bytes are wiped on drop and `Debug` prints `Key(..)`.
- `seal(key, plaintext, aad)` writes an agentctl blob; `unseal(key, blob, aad)`
  opens a blob of agentctl or of ccswitch (read-only compatibility for
  `migrate ccswitch`).
- `make_check(key)` / `verify_key(key, blob)`: a check blob, the text
  `agentctl key check v1` sealed under the AAD `check`. `verify_key` also
  accepts ccswitch's `check.enc` (text `ccswitch key check v1`), so migration
  can test a ccswitch key before it re-encrypts anything.

Blob format: `magic (4) | nonce (12, random per seal) | ciphertext + 16-byte tag`.
Magic is `AGC1` for agentctl and `CCS1` for ccswitch. The AAD is not stored;
the caller supplies it (`<provider>/<name>`), so a blob moved to another
account does not open.

Errors: `CryptoError::BadKey` (wrong key, wrong AAD or a changed byte; AES-GCM
cannot tell these apart) and `CryptoError::Corrupt` (too short or unknown
magic). They convert to `AgentError` with ids `store.bad_key` and
`store.corrupt` (`crypto::errors::ALL` for the catalog), both exit code 1.
