# rachi-lock-auth

The child process of `rachi-lock` that checks a password (22.2, ADR-0042 point 4). It reads
requests from its standard input, which the parent made an anonymous `socketpair` end, and
answers yes or no, nothing else. It takes no argument and reads no environment variable; the
protocol is in `rachi-auth`.

Before it reads anything it makes itself a process that the user's other processes may not look at
(`PR_SET_DUMPABLE` 0, through `rustix`): they can open neither its files nor its memory through `/proc/<pid>`
(a password passes through that memory), `ptrace` is refused whatever the system's setting, and a crash
leaves no core file. Root still can. Test: `the_child_shows_another_process_of_the_user_neither_its_files_nor_its_memory`.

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
package). Its `auth` stack is the one of `system-auth` written out, not `include system-auth`, and **without
`pam_faillock`**: the growing pause after wrong passwords (3 wrong in a row: 5 minutes, 2 more: 15, 2 more: 20,
then every 2 more: 20; owner decision 2026-12-15) belongs to the lock itself (`rachi-lock-bridge`, see its
README), because `pam_faillock` has one threshold and one unlock time and cannot grow, and its tally in
`/run/faillock` is shared with `sudo` and the login: a count made by the lock would lock those out, and theirs
would lock the screen. The `account` stack includes `system-auth`. A wrong answer is still delayed by 3 s
(`pam_faildelay delay=3000000`, the agent's value; the owner named no number). The child waits the delay
inside `pam_authenticate`, so the bridge's patience (15 s) is well above it.

The stack, and why each jump is where it is (`pam.conf(5)`: `success=N` is `ok` that also skips the next N
modules of the stack; a skipped line is never run, so the count is of lines, not of modules that exist):

```
auth  optional                    pam_faildelay.so  delay=3000000
-auth [success=2 default=ignore]  pam_systemd_home.so
auth  [success=1 default=die]     pam_unix.so       try_first_pass nullok
auth  requisite                   pam_deny.so
auth  required                    pam_permit.so
```

- `pam_systemd_home` `success=2` skips `pam_unix` and `pam_deny` and lands on `pam_permit`: a user whose
  home is managed by systemd-homed was authenticated by it. Every other answer is `ignore` (no home record,
  or the module is not installed: the leading `-`), so the stack goes on to `pam_unix`.
- `pam_unix` `success=1` skips `pam_deny` and lands on `pam_permit`. Any other answer is `die`: the stack
  ends at once with a failure, so a wrong password never reaches the lines below it. The usual
  `default=bad` would also fail, but only after running the rest; `die` leaves no path to success.
- `pam_deny` (`requisite`, always fails) is what a password falls onto when no jump was taken, so a jump
  count that is wrong after an edit fails closed instead of reaching `pam_permit`.
- `pam_permit` is the last line and the only target of any jump; it is reached only by a jump.
- The `authfail` line that sat where `pam_deny` is now and the `authsucc` line went with `pam_faillock`; the
  jump counts stay 2 and 1 because one line still stands between `pam_unix` and `pam_permit`.

## Tests

- Always, on the host: the lint of the pam file text (`tests/pamfile.rs`: no `pam_faillock` line,
  `pam_faildelay` before `pam_unix` with its delay, `account` from `system-auth`, no `auth ... system-auth`)
  and a model of the Linux-PAM rules run over the stack against every answer `pam_systemd_home` and
  `pam_unix` can give (a wrong password never reaches success, a right one always does, every jump lands on
  `pam_permit`, `pam_unix` ends the stack on any answer but yes), the user-name lookup, and two checks against real libpam with a service the
  host does not know (PAM falls back to `other` and says no; a password with a NUL byte is a no, not a
  panic).
- **VM only (T47):** `correct_password_ok`, `wrong_password_no` (the ladder of pauses is the bridge's, tested there). libpam reads
  `/etc/pam.d`; `nonstick` cannot point it at another directory (`pam_start_confdir` is only in the raw
  `libpam-sys`, which needs `unsafe`), and a service name given as a path is cut to its last component
  (tried: PAM then used `other`). Pointing a test at a tmp root is therefore not possible without
  touching `/etc/pam.d` of the host, which a test never does, and a test never checks the password of a
  real account.

## Exit

0 when the parent closes the stream, non-zero when a frame is broken or too large.
