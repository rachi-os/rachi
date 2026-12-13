# ccswitch fixture

A ccswitch data directory made by the real Python ccswitch (its own `Store`), for the tests of
`agentctl migrate ccswitch`. Every value is fake: the key is a test key, the logins are invented,
the emails are `@example.com`. No real account was involved.

## Files

- `data/master.cred` - the master key in ccswitch's plain test format: `PLAIN` + 32 key bytes.
- `data/check.enc`, `data/accounts/{work,home,old.one}.enc` - AES-256-GCM blobs (`CCS1` + nonce + ciphertext).
- `data/meta.json`, `data/state.json` - plain metadata and state (active account `home`, 5 history entries).
- `config.json` - ccswitch settings (`autoSwitch` on, the rest default).
- `expected.json` - each account's decrypted login JSON as ccswitch returns it; the Rust test compares against it.

Accounts: `work` (valid), `home` (valid, active), `old.one` (disabled in `meta.json`, token expired:
`expiresAt` 1700000000000).

## Test key

32 bytes `0x00 0x01 ... 0x1f` (`bytes(range(32))`). Logins look like `sk-ant-oat-<name>-1` /
`sk-ant-ort-<name>-1`; they are not tokens of any service.

## How it was made

`make.py` sets `HOME`, `CCSWITCH_HOME` and `CCSWITCH_RUNTIME_DIR` to a fresh temporary directory, sets
`CCSWITCH_INSECURE_PLAIN_KEY=1`, unsets `CLAUDE_CONFIG_DIR`, builds the store there and copies it out.
It needs `cryptography` and the ccswitch sources (`src` of the ccswitch repo) on `PYTHONPATH`:

```sh
cd /tmp
env -u CLAUDE_CONFIG_DIR PYTHONPATH=<ccswitch repo>/src \
  python <this dir>/make.py <this dir>
```

The blobs and the `savedAt` / `at` timestamps differ on every run (random nonce, current time); commit the
result of one run and keep `expected.json` from the same run.
