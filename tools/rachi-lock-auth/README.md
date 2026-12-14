# rachi-lock-auth

The child process of `rachi-lock` that checks a password (22.2, ADR-0042 point 4). It reads
requests from its standard input, which the parent made an anonymous `socketpair` end, and
answers yes or no, nothing else. It takes no argument and reads no environment variable; the
protocol is in `rachi-auth`.

## Backends

- Release build: `Pam` (`src/pam.rs`): a PAM transaction of the service `rachi-lock` for the user the
  process runs as (uid from `rustix`, name from the user database of `rachi-paths`), then
  `pam_authenticate` and `pam_acct_mgmt`; yes only when both succeed. The password reaches PAM only as the
  answer to the masked prompt of the conversation; every other question (a visible prompt, a binary one)
  is refused. When the uid has no name in the database the backend refuses everything.
- Tests: a fake backend behind the cargo feature `fake-backend`. The feature is switched on only
  by the crate's own dev-dependency, so the binary of a normal build has no code for it and no
  flag or variable that could select it. The fake accepts `correct-horse`; a password that starts
  with `hang` never gets an answer (to kill the child in the middle of a check).

## Why nonstick

Our crates forbid `unsafe`, so libpam has to be reached through a wrapper that holds it. Looked at on
crates.io on 2026-12-15:

| Crate | Licence | Last release | Verdict |
|---|---|---|---|
| `nonstick` 0.1.2 | MIT | 2026-03-13 | **chosen** |
| `pam-client` 0.5.0 | MPL-2.0 | 2022-07-30 | rejected: not permissive (file-level copyleft), four years old |
| `pam` 0.8.0 | MIT OR Apache-2.0 | 2023-11-01 | rejected: over two years old, depends on `users` (unmaintained) and `pam-sys` 0.5 |
| `pam-rs` 0.9.5 | MIT | 2025-12-11 | not taken: a fork for writing PAM modules, the client side is not its aim; 1.5k downloads |

`nonstick` has a safe client API: `TransactionBuilder::new_with_service(..).username(..).build(conversation)`,
a `Conversation` trait (we answer the masked prompt), `Transaction::authenticate` and
`Transaction::account_management` (`pam_acct_mgmt`). It links plain `-lpam` (`libpam-sys` prints
`cargo:rustc-link-lib=pam`, no headers, no pkg-config, no bindgen), so it builds wherever `libpam.so` is
found; on Arch that is the package `pam` (a dependency of `base`, present in the CI container and in the
dev container, which are Arch images). Its `unsafe` stays inside `nonstick`/`libpam-sys`; ours has none.
Cost: three small crates (`libpam-sys`, `libpam-sys-helpers`, `libpam-sys-impls`) and `bitflags`. The
password is copied into an `OsString` for the answer and `nonstick` does not zeroize it; libpam keeps its
own copy until `pam_end`. The window is the one transaction, in a child process that has no other
secret; `Zeroizing` keeps the copy in `rachi-auth` clean.

## The PAM service

`distributions/arch/packaging/lock/rachi-lock` goes to `/etc/pam.d/rachi-lock` (a `backup` file of the
package). Its `auth` stack is the one of `system-auth` written out, not `include system-auth`: Arch's
`system-auth` already runs `pam_faillock` (`preauth`, `authfail`, `authsucc`) with its own limits, so an
include plus our own lines would count every wrong password twice and the limits would not be ours. The
`account` stack includes `system-auth`.

**Proposed values, not confirmed by the owner (owner 9):** 5 wrong passwords in a row lock the account for
600 seconds (`deny=5 unlock_time=600`, on the `preauth` and `authfail` lines; a lint test keeps the two
equal) and a wrong answer is delayed by 3 s (`pam_faildelay delay=3000000`; the delay is mine, owner 9 named
no number). To change them edit these lines and the constant `PROPOSED_VALUES` in `tests/pamfile.rs`.
The failure count is the user's in `/run/faillock`, shared with the login stack. The child waits the
delay inside `pam_authenticate`, so `rachi-lock` (T34) must not time the child out under about 5 s.

## Tests

- Always, on the host: the lint of the pam file text (`tests/pamfile.rs`: `preauth` before `pam_unix`,
  `authfail` after, both with the limits, `pam_faildelay` first, `account` from `system-auth`, no
  `auth ... system-auth`), the user-name lookup, and two checks against real libpam with a service the
  host does not know (PAM falls back to `other` and says no; a password with a NUL byte is a no, not a
  panic).
- **VM only (T47):** `correct_password_ok`, `wrong_password_no`, `faillock_counts_wrong_attempts`. libpam reads
  `/etc/pam.d`; `nonstick` cannot point it at another directory (`pam_start_confdir` is only in the raw
  `libpam-sys`, which needs `unsafe`), and a service name given as a path is cut to its last component
  (tried: PAM then used `other`). Pointing a test at a tmp root is therefore not possible without
  touching `/etc/pam.d` of the host, which a test never does, and a test never checks the password of a
  real account.

## Exit

0 when the parent closes the stream, non-zero when a frame is broken or too large.
