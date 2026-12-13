#!/bin/sh
# Bootstrap of `rachi adopt`: turns an installed Arch system into RachiOS in place.
#
#   curl -fsSL <address>/adopt.sh | sh -s -- --repo <url> --fingerprint <fingerprint>
#
# It does four things, in this order, and nothing else (scripts/README.md has the same
# steps by hand):
#   1. adds the signed RachiOS repository and its key, after the key's fingerprint
#      is shown and confirmed;
#   2. installs the package `rachi`;
#   3. runs `rachi adopt --dry-run`;
#   4. asks whether to continue and, on yes, runs `rachi adopt`.
#
# Exit codes: 0 done, 1 refused or declined, 2 usage, 3 unsupported system,
# 4 network or key mismatch.
#
# ADOPT_SH_ROOT (a directory prefixed to /etc) and ADOPT_SH_TTY (the file questions are
# read from) exist for the tests of this script, scripts/tests/adopt-sh-test.sh.
set -eu

ROOT="${ADOPT_SH_ROOT:-}"
TTY="${ADOPT_SH_TTY:-/dev/tty}"
REPOSITORY_CONF="$ROOT/etc/pacman.d/rachi-repository.conf"
PACMAN_CONF="$ROOT/etc/pacman.conf"
OS_RELEASE="$ROOT/etc/os-release"
INSTALL_RECORD="$ROOT/etc/rachi/install.toml"
INCLUDE_LINE="Include = /etc/pacman.d/rachi-repository.conf"

repo=""
fingerprint=""
key_url=""
assume_yes=0
dry_run_only=0
SUDO=""
workdir=""

say() { printf '%s\n' "$*"; }
fail() {
    code="$1"
    shift
    printf 'adopt.sh: %s\n' "$*" >&2
    exit "$code"
}
cleanup() { [ -z "$workdir" ] || rm -rf "$workdir"; }
trap cleanup EXIT

usage() {
    cat <<'EOF'
usage: adopt.sh --repo <url> --fingerprint <fingerprint> [--key-url <url>] [--yes] [--dry-run-only]

  --repo <url>          the signed RachiOS repository: the `Server =` line of pacman,
                        for example https://example.org/rachi/$arch
  --fingerprint <fpr>   the fingerprint of the repository key, as published by the
                        maintainers; the key is imported only when it is the same
  --key-url <url>       where the key is; default: <repo without a trailing /$arch>/rachi.gpg
  --yes                 ask nothing (VMs, agents); the fingerprint must still match
  --dry-run-only        stop after `rachi adopt --dry-run`
  -h, --help            this text

Through a pipe: curl -fsSL <address>/adopt.sh | sh -s -- --repo <url> --fingerprint <fpr>
EOF
}

parse_arguments() {
    while [ "$#" -gt 0 ]; do
        case "$1" in
        --repo | --fingerprint | --key-url)
            [ "$#" -ge 2 ] || fail 2 "$1 needs a value"
            case "$1" in
            --repo) repo="$2" ;;
            --fingerprint) fingerprint="$2" ;;
            --key-url) key_url="$2" ;;
            esac
            shift 2
            ;;
        --yes)
            assume_yes=1
            shift
            ;;
        --dry-run-only)
            dry_run_only=1
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            usage >&2
            fail 2 "unknown argument: $1"
            ;;
        esac
    done
    if [ -z "$repo" ]; then
        usage >&2
        fail 2 "no repository: the address of the RachiOS repository is not fixed yet, pass --repo <url>"
    fi
    [ -n "$fingerprint" ] || fail 2 "no fingerprint: pass --fingerprint <fingerprint> of the repository key"
    if [ -z "$key_url" ]; then
        key_url="${repo%/\$arch}/rachi.gpg"
    fi
    fingerprint="$(normalize_fingerprint "$fingerprint")"
    case "$fingerprint" in
    *[!0-9A-F]* | "") fail 2 "the fingerprint is not hexadecimal" ;;
    esac
}

normalize_fingerprint() {
    printf '%s' "$1" | tr -d ' :' | tr 'a-f' 'A-F'
}

# The same refusals, in the same words, as `rachi adopt` (crates/adopt-plan/src/build.rs).
check_system() {
    [ -r "$OS_RELEASE" ] || fail 3 "$OS_RELEASE is missing: not a system adopt can take"
    release="$(
        # shellcheck disable=SC1090
        . "$OS_RELEASE"
        printf '%s\n%s\n' "${ID:-}" "${ID_LIKE:-}"
    )"
    id="$(printf '%s\n' "$release" | sed -n 1p)"
    id_like="$(printf '%s\n' "$release" | sed -n 2p)"
    if [ -e "$INSTALL_RECORD" ] || [ "$id" = "rachios" ]; then
        fail 3 "this machine already has the install record of RachiOS; adopting it again would overwrite the record of the first run, use \`rachi adopt --undo\` to go back"
    fi
    case "$id" in
    arch) ;;
    nixos)
        fail 3 "NixOS is declarative: a system cannot be converted in place without breaking its configuration. A module for your configuration (the RachiOS NixOS module, spec 25.4) is planned instead"
        ;;
    cachyos)
        fail 3 "CachyOS is adopted after the question of repository priority is answered (spec 25.2): until then the guarantee of package versions cannot be kept"
        ;;
    *)
        fail 3 "\`$id\` is not supported: adopt accepts Arch only for now (ID_LIKE: ${id_like:-none})"
        ;;
    esac
    command -v pacman >/dev/null 2>&1 || fail 3 "pacman is not installed: adopt works on Arch with pacman"
    for tool in pacman-key curl gpg; do
        command -v "$tool" >/dev/null 2>&1 || fail 1 "$tool is needed and not found"
    done
}

# Questions come from the terminal, also when the script itself comes through a pipe.
check_prompts_possible() {
    [ "$assume_yes" -eq 1 ] && return 0
    if ! (: <"$TTY") 2>/dev/null; then
        fail 1 "no terminal to ask on; run it from a terminal or pass --yes"
    fi
    exec 3<"$TTY"
}

ask() {
    [ "$assume_yes" -eq 1 ] && return 0
    printf '%s [y/N] ' "$1" >&2
    answer=""
    read -r answer <&3 || answer=""
    case "$answer" in
    y | Y | yes | YES | Yes) return 0 ;;
    *) return 1 ;;
    esac
}

need_privilege() {
    if [ "$(id -u)" = "0" ]; then
        return 0
    fi
    command -v sudo >/dev/null 2>&1 || fail 1 "not root and sudo is not installed: run as root or install sudo"
    SUDO="sudo"
    say "Not running as root: changing the package manager, its keys and /etc needs it, so those commands run through sudo."
}

fetch_key() {
    workdir="$(mktemp -d)"
    curl -fsSL "$key_url" -o "$workdir/rachi.gpg" || fail 4 "cannot download the key from $key_url"
    keys="$(gpg --batch --show-keys --with-colons --fingerprint "$workdir/rachi.gpg" 2>/dev/null |
        awk -F: '$1 == "fpr" { print $10 }')" || keys=""
    [ -n "$keys" ] || fail 4 "$key_url holds no readable key"
    match=0
    for key in $keys; do
        [ "$(normalize_fingerprint "$key")" = "$fingerprint" ] && match=1
    done
    if [ "$match" -ne 1 ]; then
        fail 4 "key mismatch: the key at $key_url has the fingerprint(s) $(printf '%s' "$keys" | tr '\n' ' ')but $fingerprint was given; nothing was changed"
    fi
}

confirm_key() {
    say "Key fingerprint of the RachiOS repository (matches the one given): $fingerprint"
    ask "Trust this key and add the repository $repo?" || fail 1 "declined; nothing was changed"
}

add_repository() {
    say "Adding the repository to $REPOSITORY_CONF"
    $SUDO mkdir -p "$(dirname "$REPOSITORY_CONF")"
    printf '[rachi]\nSigLevel = Required DatabaseOptional\nServer = %s\n' "$repo" | $SUDO tee "$REPOSITORY_CONF" >/dev/null
    if ! grep -qxF "$INCLUDE_LINE" "$PACMAN_CONF" 2>/dev/null; then
        printf '\n%s\n' "$INCLUDE_LINE" | $SUDO tee -a "$PACMAN_CONF" >/dev/null
    fi
    $SUDO pacman-key --add "$workdir/rachi.gpg"
    $SUDO pacman-key --lsign-key "$fingerprint"
}

install_rachi() {
    say "Installing the package rachi"
    $SUDO pacman -Syu --needed --noconfirm rachi
}

run_adopt() {
    say "Plan (nothing is changed):"
    $SUDO rachi adopt --dry-run </dev/null || fail 1 "rachi adopt --dry-run did not finish; nothing was adopted"
    if [ "$dry_run_only" -eq 1 ]; then
        say "--dry-run-only: stopping here. Continue with: sudo rachi adopt"
        exit 0
    fi
    ask "Continue and adopt this system?" || fail 1 "declined; the repository and the package rachi stay, run \`sudo rachi adopt\` when ready"
    if [ "$assume_yes" -eq 1 ]; then
        $SUDO rachi adopt </dev/null
    else
        $SUDO rachi adopt <&3
    fi
}

main() {
    parse_arguments "$@"
    check_system
    check_prompts_possible
    need_privilege
    fetch_key
    confirm_key
    add_repository
    install_rachi
    run_adopt
}

main "$@"
