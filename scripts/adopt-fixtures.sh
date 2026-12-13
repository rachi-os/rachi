#!/usr/bin/env bash
# Makes the foreign systems the `adopt` scenarios of the VM harness start from: a
# stock Arch, laid out the way archinstall lays it out, built with pacstrap.
#
#   adopt-fixtures.sh <out-dir> --test-agent <rachi-testagent> --packages <dir>
#
#   --test-agent   the guest agent binary (what scripts/iso-build.sh --test-agent takes)
#   --packages     the `rachi` package(s) built by scripts/build-package.sh; they go into the
#                  local repository, with every dependency they pull from the mirrors
#
#   ADOPT_FIXTURES_DRY_RUN=1   print every step, change nothing (needs no root, no tools)
#
# Runs as root on Arch with network and a real kernel: the `iso` workflow runs it in a
# privileged `archlinux/archlinux:base-devel` container (the same way as the image job), because
# losetup and mount need real root. NEVER run it on a workstation directly: it makes loop
# devices and mounts. In a container the pacman cache can be mounted on /var/cache/pacman/pkg.
#
# Output (<out-dir>):
#
#   adopt-arch-btrfs.qcow2   GPT: ESP (FAT32, 1.25 GiB, label ESP, mounted on /boot) + btrfs root
#                            (label archroot) with archinstall's subvolumes
#                            @ (/), @home, @log (/var/log), @pkg (/var/cache/pacman/pkg),
#                            @.snapshots (/.snapshots), mounted compress=zstd
#   adopt-arch-ext4.qcow2    the same, the root is ext4 (label archroot)
#   adopt-repo/              pacman repository `rachi-adopt`: our packages and every dependency
#                            they need beyond the stock system (the guest has no network)
#   adopt-repo.img           the same as one ext4 filesystem, label RACHI_ADOPT_REPO, to attach
#                            as the read-only second disk (like pkg-fixtures.img)
#   adopt-fixtures.json      the names, labels and packages above
#
# The disks are qcow2 (zstd-compressed clusters): it is the format rachi-vmtest boots
# (qemu.rs: `format=qcow2`), UEFI, no LUKS, no network.
#
# The archinstall layout. archinstall's "best-effort default partition layout" with btrfs makes
# the subvolumes @, @home, @log, @pkg and @.snapshots, and mounts them on /, /home, /var/log,
# /var/cache/pacman/pkg and /.snapshots (Arch wiki, "Archinstall"; archinstall's
# BtrfsMountOption / SubvolumeModification defaults). With GRUB archinstall mounts the ESP on /boot,
# so the kernel and the initramfs are on the FAT32 partition and `grub-install` runs with
# `--efi-directory=/boot --removable`. This is from the documentation and memory of the
# installer, not checked against its source on this machine.
#
# Deviations, all on purpose: GRUB's grub.cfg is written by hand (grub-mkconfig needs the
# device of the root, which a loop device in a container cannot give it; the file has the same
# entries), the kernel line has `console=ttyS0` so that the harness reads the console, the
# initramfs has no `autodetect` hook (it would take the modules of the CI runner, not of a
# QEMU guest), and the user `rachi` / password `rachi` (public, test only) is in `wheel`.
set -euo pipefail

usage="usage: adopt-fixtures.sh <out-dir> --test-agent <binary> --packages <dir>"
disk_mib=6144
esp_mib=1024
repo_name="rachi-adopt"
repo_label="RACHI_ADOPT_REPO"
# Stock system: what archinstall's minimal profile would install, plus GRUB and what the tests need.
base_packages=(base linux mkinitcpio grub efibootmgr openssh sudo)
dry_run="${ADOPT_FIXTURES_DRY_RUN:-}"

out_dir=""
agent=""
own_packages=""
adopt_lists="$(dirname "$(realpath "$0")")/../distributions/arch/adopt"
session_list="$adopt_lists/packages.txt"
takeover_list="$adopt_lists/takeover-packages.txt"
while [ $# -gt 0 ]; do
    case "$1" in
        --test-agent) agent="${2:?$usage}"; shift 2 ;;
        --packages) own_packages="${2:?$usage}"; shift 2 ;;
        -*) echo "$usage" >&2; exit 1 ;;
        *) [ -z "$out_dir" ] || { echo "$usage" >&2; exit 1; }; out_dir="$1"; shift ;;
    esac
done
[ -n "$out_dir" ] && [ -n "$agent" ] && [ -n "$own_packages" ] || { echo "$usage" >&2; exit 1; }
if [ -z "$dry_run" ]; then
    [ "$(id -u)" = 0 ] || { echo "adopt-fixtures.sh needs root (in a container)" >&2; exit 1; }
    [ -x "$agent" ] || { echo "no test agent: $agent" >&2; exit 1; }
    compgen -G "$own_packages/*.pkg.tar.zst" >/dev/null || { echo "no package in $own_packages" >&2; exit 1; }
    agent="$(realpath "$agent")"
    own_packages="$(realpath "$own_packages")"
    mkdir -p "$out_dir"
    out_dir="$(realpath "$out_dir")"
fi

# ---------------------------------------------------------------------------
# Steps that change something go through these three, so that a dry run prints them.
# ---------------------------------------------------------------------------

# run <command...>
run() {
    if [ -n "$dry_run" ]; then echo "+ $*"; else "$@"; fi
}

# capture <placeholder> <command...>: prints what the command prints (the placeholder in a dry run).
capture() {
    local placeholder="$1"
    shift
    if [ -n "$dry_run" ]; then
        echo "+ $* -> $placeholder" >&2
        echo "$placeholder"
    else
        "$@"
    fi
}

# put <file> [mode]: the file gets standard input.
put() {
    if [ -n "$dry_run" ]; then
        echo "+ write $1 (mode ${2:-644})"
        cat >/dev/null
    else
        install -D -m "${2:-644}" /dev/stdin "$1"
    fi
}

work="$(mktemp -d)"
mounted=()
loops=()
cleanup() {
    local index
    for ((index = ${#mounted[@]} - 1; index >= 0; index--)); do
        umount -R "${mounted[index]}" 2>/dev/null || true
    done
    for index in "${loops[@]}"; do losetup --detach "$index" 2>/dev/null || true; done
    rm -rf "$work"
}
trap cleanup EXIT

# mount_at <directory> <mount arguments...>
mount_at() {
    local directory="$1"
    shift
    run mkdir -p "$directory"
    run mount "$@" "$directory"
    mounted+=("$directory")
}

# loop_of <file> <offset-bytes> <size-bytes>: one loop device for one partition. Partition nodes
# (loop0p1) do not exist in a container, so each partition is its own loop device with an offset.
loop_of() {
    local device
    device="$(capture /dev/loopN losetup --find --show --offset "$2" --sizelimit "$3" "$1")"
    loops+=("$device")
    echo "$device"
}

# ---------------------------------------------------------------------------
# One system
# ---------------------------------------------------------------------------

# partition <raw-disk>: GPT, ESP then root. Offsets are in 512-byte sectors.
partition() {
    local esp_sectors=$((esp_mib * 2048))
    local root_start=$((2048 + esp_sectors))
    # A MiB at the end stays free for the backup table.
    local root_sectors=$((disk_mib * 2048 - root_start - 2048))
    run truncate -s "${disk_mib}M" "$1"
    run sfdisk --quiet "$1" <<LAYOUT
label: gpt
start=2048, size=$esp_sectors, type=U, name="EFI system partition"
start=$root_start, size=$root_sectors, type=4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709, name="Linux root (x86-64)"
LAYOUT
    esp_offset=$((2048 * 512))
    esp_size=$((esp_sectors * 512))
    root_offset=$((root_start * 512))
    root_size=$((root_sectors * 512))
}

# make_root_filesystem <device> <fstype> <mount-point>: mounts what archinstall would mount.
make_root_filesystem() {
    local device="$1" fstype="$2" root="$3" subvolume
    case "$fstype" in
        btrfs)
            run mkfs.btrfs --quiet --force --label archroot "$device"
            mount_at "$work/top" "$device"
            for subvolume in @ @home @log @pkg @.snapshots; do
                run btrfs subvolume create "$work/top/$subvolume"
            done
            run umount "$work/top"
            unset 'mounted[-1]'
            mount_at "$root" -o compress=zstd,subvol=@ "$device"
            mount_at "$root/home" -o compress=zstd,subvol=@home "$device"
            mount_at "$root/var/log" -o compress=zstd,subvol=@log "$device"
            mount_at "$root/var/cache/pacman/pkg" -o compress=zstd,subvol=@pkg "$device"
            mount_at "$root/.snapshots" -o compress=zstd,subvol=@.snapshots "$device"
            ;;
        ext4)
            run mkfs.ext4 -q -F -L archroot "$device"
            mount_at "$root" "$device"
            ;;
    esac
}

# uuid_of <device>
uuid_of() {
    capture "UUID-of-$(basename "$1")" blkid --match-tag UUID --output value "$1"
}

write_fstab() { # <root> <fstype> <root-device> <esp-device>
    local root="$1" fstype="$2" root_uuid esp_uuid
    root_uuid="$(uuid_of "$3")"
    esp_uuid="$(uuid_of "$4")"
    {
        if [ "$fstype" = btrfs ]; then
            local options="rw,relatime,compress=zstd:3,space_cache=v2"
            printf 'UUID=%s /                       btrfs %s,subvol=/@ 0 0\n' "$root_uuid" "$options"
            printf 'UUID=%s /home                   btrfs %s,subvol=/@home 0 0\n' "$root_uuid" "$options"
            printf 'UUID=%s /var/log                btrfs %s,subvol=/@log 0 0\n' "$root_uuid" "$options"
            printf 'UUID=%s /var/cache/pacman/pkg   btrfs %s,subvol=/@pkg 0 0\n' "$root_uuid" "$options"
            printf 'UUID=%s /.snapshots             btrfs %s,subvol=/@.snapshots 0 0\n' "$root_uuid" "$options"
        else
            printf 'UUID=%s /                       ext4  rw,relatime 0 1\n' "$root_uuid"
        fi
        printf 'UUID=%s /boot                   vfat  rw,relatime,fmask=0022,dmask=0022,codepage=437,iocharset=ascii,shortname=mixed,utf8,errors=remount-ro 0 2\n' "$esp_uuid"
    } | put "$root/etc/fstab"
}

# No `autodetect`: it keeps only the modules of the machine that builds the image.
write_initramfs_config() { # <root>
    put "$1/etc/mkinitcpio.conf.d/fixture.conf" <<'CONF'
HOOKS=(base udev modconf kms keyboard keymap consolefont block filesystems)
CONF
}

# The same agent and unit as scripts/iso-build.sh --test-agent gives the live image.
plant_test_agent() { # <root>
    local root="$1"
    run install -D -m 0755 "$agent" "$root/usr/local/bin/rachi-testagent"
    put "$root/etc/systemd/system/rachi-testagent.service" <<'UNIT'
[Unit]
Description=Guest agent of the VM test harness (test images only)

[Service]
ExecStart=/usr/local/bin/rachi-testagent
Restart=always
RestartSec=1

[Install]
WantedBy=multi-user.target
UNIT
    run systemctl --root="$root" enable rachi-testagent.service sshd.service
}

configure_system() { # <root>
    local root="$1"
    echo archlinux | put "$root/etc/hostname"
    echo 'LANG=en_US.UTF-8' | put "$root/etc/locale.conf"
    run sed -i 's/^#en_US.UTF-8/en_US.UTF-8/' "$root/etc/locale.gen"
    run arch-chroot "$root" locale-gen
    run ln -sf /usr/share/zoneinfo/UTC "$root/etc/localtime"
    run useradd --root "$root" --create-home --groups wheel --shell /bin/bash rachi
    local hash
    # shellcheck disable=SC2016
    hash="$(capture '$6$hash' openssl passwd -6 rachi)"
    run usermod --root "$root" --password "$hash" rachi
    echo '%wheel ALL=(ALL:ALL) ALL' | put "$root/etc/sudoers.d/10-wheel" 440
    plant_test_agent "$root"
}

install_bootloader() { # <root> <fstype> <root-device> <esp-device>
    local root="$1" fstype="$2" root_uuid esp_uuid flags="rw loglevel=3 console=tty0 console=ttyS0"
    root_uuid="$(uuid_of "$3")"
    esp_uuid="$(uuid_of "$4")"
    [ "$fstype" = btrfs ] && flags="rootflags=subvol=@ $flags"
    # grub-install finds the device of /boot through /dev: the loop device must be there.
    run arch-chroot "$root" grub-install --target=x86_64-efi --efi-directory=/boot \
        --boot-directory=/boot --bootloader-id=GRUB --removable --no-nvram
    put "$root/boot/grub/grub.cfg" <<GRUBCFG
set default=0
set timeout=2

menuentry 'Arch Linux' {
    linux /vmlinuz-linux root=UUID=$root_uuid $flags
    initrd /initramfs-linux.img
}

menuentry 'Arch Linux (fallback initramfs)' {
    linux /vmlinuz-linux root=UUID=$root_uuid $flags
    initrd /initramfs-linux-fallback.img
}
GRUBCFG
    # The loop devices are partitions without their disk, so the prefix grub-install embeds names a
    # device the guest never has (it stops in `grub rescue`, "unknown filesystem"). The removable
    # loader is rebuilt standalone: it finds the ESP by its UUID and reads the same grub.cfg; its modules
    # stay in the image (the prefix is not moved), so nothing is read from /boot/grub/x86_64-efi.
    put "$root/boot/grub/find-esp.cfg" <<STUB
search --no-floppy --fs-uuid --set=root $esp_uuid
configfile (\$root)/grub/grub.cfg
STUB
    run arch-chroot "$root" grub-mkstandalone --format=x86_64-efi --output=/boot/EFI/BOOT/BOOTX64.EFI \
        --modules="part_gpt fat search search_fs_uuid configfile normal linux" \
        "boot/grub/grub.cfg=/boot/grub/find-esp.cfg"
}

# build_system <name> <fstype>: leaves $work/<name>.raw ready and converts it to <out-dir>/<name>.qcow2.
build_system() {
    local name="$1" fstype="$2" raw="$work/$1.raw" root="$work/$1-root"
    local esp_device root_device
    echo "== $name ($fstype)"
    partition "$raw"
    esp_device="$(loop_of "$raw" "$esp_offset" "$esp_size")"
    root_device="$(loop_of "$raw" "$root_offset" "$root_size")"
    run mkfs.fat -F 32 -n ESP "$esp_device"
    make_root_filesystem "$root_device" "$fstype" "$root"
    mount_at "$root/boot" "$esp_device"
    write_initramfs_config "$root"
    # -c: packages come from the host's cache, not into the target's (@pkg stays empty).
    # -C: the Arch container's pacman.conf has NoExtract for etc/pacman.conf, the mirror list,
    # locales and docs; a stock install has them, so its config is the container's without those.
    grep -v '^[[:space:]]*NoExtract' /etc/pacman.conf | put "$work/pacstrap.conf"
    run pacstrap -C "$work/pacstrap.conf" -K -c "$root" "${base_packages[@]}" "$([ "$fstype" = btrfs ] && echo btrfs-progs || echo e2fsprogs)"
    run test -f "$root/etc/pacman.conf"
    write_fstab "$root" "$fstype" "$root_device" "$esp_device"
    configure_system "$root"
    install_bootloader "$root" "$fstype" "$root_device" "$esp_device"
    run sync
    # The repository is resolved against the ext4 system: it lacks btrfs-progs and what that
    # needs, which the btrfs system has, so one repository serves both.
    if [ "$fstype" = ext4 ] && [ -z "${repo_built-}" ]; then
        build_repository "$root"
        repo_built=1
    fi
    # pacman checked signatures inside the root: its gpg-agent and dirmngr keep the mount busy.
    run gpgconf --homedir "$root/etc/pacman.d/gnupg" --kill all || true
    run umount -R "$root"
    mounted=()
    for device in "${loops[@]}"; do run losetup --detach "$device"; done
    loops=()
    run qemu-img convert -f raw -O qcow2 -c -o compression_type=zstd "$raw" "$out_dir/$name.qcow2"
    run rm -f "$raw"
}

# ---------------------------------------------------------------------------
# The repository of our packages
# ---------------------------------------------------------------------------

# build_repository <stock-root>: our packages and the dependencies the stock system lacks. They are
# looked up against the database of the stock system, so what it has is not downloaded again.
build_repository() {
    local root="$1" repository="$out_dir/adopt-repo" names config="$work/repo-pacman.conf"
    echo "== $repo_name"
    run rm -rf "$repository"
    run mkdir -p "$repository"
    run cp "$own_packages"/*.pkg.tar.zst "$repository/"
    # shellcheck disable=SC2016
    names="$(capture rachi bash -c 'for file in "$1"/*.pkg.tar.zst; do pacman -Qpq "$file"; done' _ "$own_packages")"
    # What `rachi adopt` installs comes from the same list the plan reads.
    # The bootloader takeover installs limine, systemd-ukify and efibootmgr the same way; the stock
    # disks already have efibootmgr (base_packages), so `--needed` skips it and only the other two
    # and their dependencies are fetched.
    names="$names $(grep -hv -e '^#' -e '^[[:space:]]*$' "$session_list" "$takeover_list" | tr '\n' ' ')"
    put "$config" <<CONF
[options]
Architecture = auto
SigLevel = Never
LocalFileSigLevel = Never

[$repo_name]
Server = file://$repository

$(cat /etc/pacman.conf 2>/dev/null | sed -n '/^\[core\]/,$p')
CONF
    run repo-add --quiet "$repository/$repo_name.db.tar.zst" "$repository"/*.pkg.tar.zst
    # shellcheck disable=SC2086
    run pacman --config "$config" --root "$root" --dbpath "$root/var/lib/pacman" --cachedir "$repository" \
        -Syw --noconfirm --needed --disable-sandbox $names
    run rm -f "$repository"/*.sig
    run repo-add --quiet "$repository/$repo_name.db.tar.zst" "$repository"/*.pkg.tar.zst
    run rm -f "$repository"/*.old
    make_repository_image "$repository"
}

# make_repository_image <directory>: the smallest ext4 the repository fits in, like pkg-fixtures.sh.
make_repository_image() {
    local directory="$1" image="$out_dir/adopt-repo.img" bytes inodes
    if [ -n "$dry_run" ]; then
        run mke2fs -t ext4 -L "$repo_label" -d "$directory" "$image"
        return
    fi
    inodes=$(( $(find "$directory" | wc -l) + 64 ))
    bytes=$(( $(du -s --block-size=4096 "$directory" | cut -f1) * 4096 ))
    bytes=$(( bytes + bytes / 50 + 2 * 1024 * 1024 ))
    run rm -f "$image"
    run truncate -s "$bytes" "$image"
    run mke2fs -q -t ext4 -L "$repo_label" -O ^has_journal -m 0 -b 4096 -N "$inodes" \
        -E root_owner=0:0 -d "$directory" "$image"
}

write_manifest() {
    put "$out_dir/adopt-fixtures.json" <<MANIFEST
{
  "disks": {
    "adopt-arch-btrfs": {"file": "adopt-arch-btrfs.qcow2", "root": "btrfs", "subvolumes": ["@", "@home", "@log", "@pkg", "@.snapshots"]},
    "adopt-arch-ext4": {"file": "adopt-arch-ext4.qcow2", "root": "ext4"}
  },
  "repository": {"name": "$repo_name", "directory": "adopt-repo", "image": "adopt-repo.img", "label": "$repo_label"},
  "user": "rachi",
  "bootloader": "grub",
  "firmware": "uefi"
}
MANIFEST
}

if [ -z "$dry_run" ]; then
    pacman -Syu --noconfirm --needed arch-install-scripts qemu-img btrfs-progs dosfstools
fi
build_system adopt-arch-btrfs btrfs
build_system adopt-arch-ext4 ext4
write_manifest
[ -n "$dry_run" ] || ls -lh "$out_dir"
