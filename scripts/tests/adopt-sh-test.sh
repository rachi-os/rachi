#!/usr/bin/env bash
# Tests of scripts/adopt.sh against a fake root and fake pacman, pacman-key, sudo, rachi, curl,
# gpg and id in PATH. Nothing on the machine is touched.
#
#   scripts/tests/adopt-sh-test.sh
# shellcheck disable=SC2016
set -u

here="$(cd "$(dirname "$0")" && pwd)"
script="$here/../adopt.sh"
fingerprint="0123456789ABCDEF0123456789ABCDEF01234567"
failures=0
shell="$(command -v sh)"
cases=0
base="$(mktemp -d)"
trap 'rm -rf "$base"' EXIT

# A fresh sandbox: $root (fake /etc), $bin (fake commands), $log (every call, in order).
new_sandbox() {
    sandbox="$(mktemp -d -p "$base")"
    root="$sandbox/root"
    bin="$sandbox/bin"
    log="$sandbox/calls.log"
    mkdir -p "$root/etc/pacman.d" "$bin"
    : >"$log"
    printf 'ID=arch\n' >"$root/etc/os-release"
    printf '[options]\nArchitecture = auto\n' >"$root/etc/pacman.conf"
    for name in pacman pacman-key rachi; do
        cat >"$bin/$name" <<FAKE
#!/bin/sh
echo "$name \$*" >>"$log"
[ "$name" = rachi ] && [ "\${FAKE_RACHI_FAIL:-}" = "\$1 \$2" ] && exit 1
exit 0
FAKE
    done
    cat >"$bin/sudo" <<FAKE
#!/bin/sh
echo "sudo \$*" >>"$log"
exec "\$@"
FAKE
    cat >"$bin/id" <<FAKE
#!/bin/sh
echo "\${FAKE_UID:-1000}"
FAKE
    cat >"$bin/curl" <<FAKE
#!/bin/sh
echo "curl \$*" >>"$log"
[ -z "\${FAKE_CURL_FAIL:-}" ] || exit 22
while [ \$# -gt 0 ]; do [ "\$1" = -o ] && out="\$2"; shift; done
echo key >"\$out"
FAKE
    cat >"$bin/gpg" <<FAKE
#!/bin/sh
echo "gpg \$*" >>"$log"
echo "fpr:::::::::\${FAKE_KEY_FPR:-$fingerprint}:"
FAKE
    chmod +x "$bin"/*
    for tool in awk basename cat dirname grep mkdir mktemp rm sed tee tr wc; do
        ln -s "$(command -v "$tool")" "$bin/$tool"
    done
    answers="$sandbox/answers"
    : >"$answers"
}

# run_script <args...>: sets $status, $output. Keeps only the fakes, sh and coreutils in PATH.
run_script() {
    output="$(
        PATH="$bin" \
            ADOPT_SH_ROOT="$root" ADOPT_SH_TTY="${tty:-$answers}" \
            "$shell" "$script" "$@" 2>&1 </dev/null
    )"
    status=$?
}

check() {
    cases=$((cases + 1))
    if [ "$2" = "$3" ]; then
        printf 'ok   %s\n' "$1"
    else
        failures=$((failures + 1))
        printf 'FAIL %s: expected [%s], got [%s]\n--- output:\n%s\n--- calls:\n%s\n' "$1" "$3" "$2" "$output" "$(cat "$log")"
    fi
}

calls() { sed 's/ .*//' "$log" | tr '\n' ' '; }
mutating_calls() { grep -cE '^(pacman|pacman-key|rachi) ' "$log"; }
common=(--repo 'https://example.org/rachi/$arch' --fingerprint "$fingerprint")

new_sandbox
run_script
check "no repository: usage" "$status" 2
check "no repository: says so" "$(printf '%s' "$output" | grep -c 'no repository')" 1

new_sandbox
run_script --repo https://example.org/x
check "no fingerprint: usage" "$status" 2

new_sandbox
run_script --bogus
check "unknown flag: usage" "$status" 2

new_sandbox
printf 'ID=fedora\nID_LIKE="rhel"\n' >"$root/etc/os-release"
run_script "${common[@]}" --yes
check "other distribution refused" "$status" 3
check "other distribution: adopt's wording" \
    "$(printf '%s' "$output" | grep -c '`fedora` is not supported: adopt accepts Arch only for now (ID_LIKE: rhel)')" 1
check "other distribution: nothing called" "$(wc -l <"$log")" 0

new_sandbox
printf 'ID=cachyos\nID_LIKE=arch\n' >"$root/etc/os-release"
run_script "${common[@]}" --yes
check "cachyos refused" "$status" 3

new_sandbox
rm "$bin/pacman"
run_script "${common[@]}" --yes
check "no pacman refused" "$status" 3

new_sandbox
FAKE_KEY_FPR=FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF run_script "${common[@]}" --yes
check "fingerprint mismatch: exit" "$status" 4
check "fingerprint mismatch: no change to the system" "$(mutating_calls)" 0
check "fingerprint mismatch: no repository file" "$(test -e "$root/etc/pacman.d/rachi-repository.conf" && echo yes || echo no)" no

new_sandbox
FAKE_CURL_FAIL=1 run_script "${common[@]}" --yes
check "key download fails: exit" "$status" 4

new_sandbox
run_script "${common[@]}" --yes
check "--yes without a tty: exit" "$status" 0
check "--yes: sudo used when not root" "$(grep -c '^sudo ' "$log")" 8
check "--yes: says why sudo" "$(printf '%s' "$output" | grep -c 'through sudo')" 1
check "repository file shape" "$(cat "$root/etc/pacman.d/rachi-repository.conf")" '[rachi]
SigLevel = Required DatabaseOptional
Server = https://example.org/rachi/$arch'
check "pacman.conf includes it" "$(grep -c '^Include = /etc/pacman.d/rachi-repository.conf$' "$root/etc/pacman.conf")" 1

new_sandbox
FAKE_UID=0 run_script "${common[@]}" --yes
check "root: no sudo" "$(grep -c '^sudo ' "$log")" 0
check "root: order of calls" "$(calls)" "curl gpg pacman-key pacman-key pacman rachi rachi "
check "root: key trusted after import" "$(grep '^pacman-key --add' "$log" | sed 's/ [^ ]*$//');$(grep '^pacman-key --lsign' "$log" | tr '\n' ';')" "pacman-key --add;pacman-key --lsign-key $fingerprint;"
check "root: sync and install rachi" "$(grep '^pacman ' "$log")" "pacman -Syu --needed --noconfirm rachi"
check "root: dry run before adopt" "$(grep '^rachi' "$log" | tr '\n' ';')" "rachi adopt --dry-run;rachi adopt;"
FAKE_UID=0 run_script "${common[@]}" --yes
check "second run: include line not doubled" "$(grep -c '^Include = /etc/pacman.d/rachi-repository.conf$' "$root/etc/pacman.conf")" 1

new_sandbox
tty="$sandbox/missing-tty" FAKE_UID=0 run_script "${common[@]}"
check "no tty and no --yes: refused" "$status" 1
check "no tty and no --yes: nothing changed" "$(wc -l <"$log")" 0

new_sandbox
tty="$sandbox/missing-tty" FAKE_UID=0 run_script "${common[@]}"
check "unreadable tty: refused" "$status" 1

new_sandbox
printf 'y\ny\n' >"$answers"
FAKE_UID=0 run_script "${common[@]}"
check "tty answers yes twice: done" "$status" 0
check "tty: adopt ran" "$(grep -c '^rachi adopt$' "$log")" 1

new_sandbox
printf 'n\n' >"$answers"
FAKE_UID=0 run_script "${common[@]}"
check "tty declines the key: exit" "$status" 1
check "tty declines the key: nothing changed" "$(mutating_calls)" 0

new_sandbox
printf 'y\nn\n' >"$answers"
FAKE_UID=0 run_script "${common[@]}"
check "tty declines the plan: exit" "$status" 1
check "tty declines the plan: dry run only" "$(grep '^rachi' "$log")" "rachi adopt --dry-run"

new_sandbox
FAKE_UID=0 run_script "${common[@]}" --yes --dry-run-only
check "--dry-run-only: exit" "$status" 0
check "--dry-run-only: no adopt" "$(grep '^rachi' "$log")" "rachi adopt --dry-run"

new_sandbox
FAKE_UID=0 FAKE_RACHI_FAIL="adopt --dry-run" run_script "${common[@]}" --yes
check "failed dry run: refused" "$status" 1
check "failed dry run: no adopt" "$(grep -c '^rachi adopt$' "$log")" 0

new_sandbox
rm "$bin/sudo"
run_script "${common[@]}" --yes
check "not root and no sudo: refused" "$status" 1

printf '\n%d cases, %d failed\n' "$cases" "$failures"
[ "$failures" -eq 0 ]
