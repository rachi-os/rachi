#!/usr/bin/env bash
# Checks what the packages are made of without makepkg: the file list of
# `rachi-mod-wm-niri` (the bridge and the session configuration of niri with its
# user unit), its licence line, and that `rachi` has no bridge; what
# `rachi-mod-shell-rachi` takes from apps/rachi-shell; that the live image
# names what the shell needs.
# makepkg itself runs in CI (scripts/build-package.sh).
# shellcheck disable=SC2016
set -euo pipefail
cd "$(dirname "$0")/../.."

niri_package=distributions/arch/packaging/rachi-mod-wm-niri/PKGBUILD
rachi_files=distributions/arch/packaging/files.toml
failures=0

expect() {
    local description="$1"
    shift
    if "$@" >/dev/null 2>&1; then
        echo "ok   $description"
    else
        echo "FAIL $description"
        failures=$((failures + 1))
    fi
}

expect "licence of the niri package is GPL-3.0-or-later" grep -qxF 'license=(GPL-3.0-or-later)' "$niri_package"
expect "the niri package depends on rachi and niri" grep -qxF 'depends=(rachi niri)' "$niri_package"
expect "the niri package installs the bridge to /usr/bin" grep -qF '"$pkgdir/usr/bin/rachi-niri-bridge"' "$niri_package"
expect "the niri package installs the manifest where rachi-module reads it" \
    grep -qF '"$pkgdir/usr/share/rachi/modules/wm/niri.toml"' "$niri_package"
expect "the niri package installs its licence" \
    grep -qF '"$pkgdir/usr/share/licenses/$pkgname/LICENSE"' "$niri_package"
expect "the package is named rachi-mod-wm-niri" grep -qxF 'pkgname=rachi-mod-wm-niri' "$niri_package"
expect "the manifest and the licence exist" test -f distributions/arch/packaging/modules/wm/niri.toml -a -f tools/rachi-niri-bridge/LICENSE
expect "the licence file is the GPL" grep -q 'GNU GENERAL PUBLIC LICENSE' tools/rachi-niri-bridge/LICENSE
expect "rachi has no bridge program" bash -c "! grep -q 'rachi-niri-bridge' $rachi_files"
expect "rachi does not ship the niri manifest" bash -c "! grep -q 'modules/wm/niri' $rachi_files"
expect "the rachi licence list has no GPL" bash -c "! grep -q 'GPL' distributions/arch/packaging/rachi/PKGBUILD"
expect "build-package.sh builds the three packages" \
    grep -qxF 'all_packages=(rachi rachi-mod-wm-niri rachi-mod-shell-rachi)' scripts/build-package.sh
# The session configuration of niri (spec 08.1): the template of the defaults layer, and the
# user unit that lays the template into a home that has none, before niri starts.
niri_defaults=dotfiles/apps/niri
for file in config.template.kdl meta.toml; do
    expect "the defaults layer has niri/$file" test -s "$niri_defaults/$file"
    expect "the niri package installs the default $file" \
        grep -qF "\"\$pkgdir/usr/share/rachi/defaults/niri/$file\"" "$niri_package"
done
expect "build-package.sh hands the defaults layer of niri to the package" \
    grep -qxF 'cp -r dotfiles/apps/niri "$work/repo/dotfiles/apps/niri"' scripts/build-package.sh
niri_unit=distributions/arch/packaging/rachi-mod-wm-niri/rachi-niri-config.service
niri_program=distributions/arch/packaging/rachi-mod-wm-niri/rachi-niri-config
expect "the niri package installs the unit of the session configuration" \
    grep -qF '"$pkgdir/usr/lib/systemd/user/rachi-niri-config.service"' "$niri_package"
expect "niri wants the unit, so no session starts without it" \
    grep -qF '"$pkgdir/usr/lib/systemd/user/niri.service.wants/rachi-niri-config.service"' "$niri_package"
expect "the unit is done before niri reads its configuration" grep -qxF 'Before=niri.service' "$niri_unit"
expect "the unit runs the program of the package and nothing else" \
    bash -c "[ \"\$(grep '^ExecStart' $niri_unit)\" = 'ExecStart=/usr/lib/rachi/rachi-niri-config' ]"
expect "the niri package installs the program the unit runs, to be run" \
    grep -qF 'install -D -m 755 "$unit/rachi-niri-config" "$pkgdir/usr/lib/rachi/rachi-niri-config"' "$niri_package"
expect "the program is a file that can be run" test -x "$niri_program"
# A copy that keeps the owner of the packaged file fails for a user (systemd-tmpfiles `C` did, with the
# file made and the unit failed): the program copies the content only.
expect "the program copies the template without its owner, mode or times" \
    grep -qF 'cp --no-preserve=all "$defaults/niri/config.template.kdl" "$file"' "$niri_program"
expect "nothing of the session configuration replaces or removes a file" \
    bash -c "! grep -vE '^\s*#' $niri_program | sed 's|>/dev/null 2>&1||g' | grep -qE '\b(rm|mv|ln -s?f|cp -f|install)\b|>'"
expect "the session configuration is in no package but the niri one" \
    bash -c "! grep -q 'niri' $rachi_files distributions/arch/packaging/rachi-mod-shell-rachi/PKGBUILD"
expect "adopt puts the niri module package beside niri" \
    grep -qxF 'rachi-mod-wm-niri' distributions/arch/adopt/packages.txt
expect "the installer puts the module package of each chosen compositor on the disk" \
    grep -qF 'rachi-mod-wm-{compositor}' crates/install-plan/src/plan.rs
expect "adopt puts the shell module package on the machine" \
    grep -qxF 'rachi-mod-shell-rachi' distributions/arch/adopt/packages.txt
expect "the installer puts the shell module package on the disk" \
    grep -qF '"rachi-mod-shell-rachi"' crates/install-plan/src/plan.rs
for package in rachi rachi-mod-wm-niri rachi-mod-shell-rachi; do
    expect "the package $package has a PKGBUILD and a README" \
        test -f "distributions/arch/packaging/$package/PKGBUILD" -a -f "distributions/arch/packaging/$package/README.md"
done

# Our session units live in rachi-session.target (ADR-0069), which only the session of our compositor pulls in.
session_dir=distributions/arch/packaging/rachi
session_target="$session_dir/rachi-session.target"
session_env="$session_dir/rachi-session-env.service"
expect "the session target exists" test -s "$session_target"
expect "the session target is bound to and ordered after the graphical session" \
    bash -c "grep -qxF 'BindsTo=graphical-session.target' $session_target && grep -qxF 'After=graphical-session.target' $session_target"
expect "the unit of the variable sets and unsets RACHI_SESSION and hangs on the target" \
    bash -c "grep -qxF 'ExecStart=/usr/bin/systemctl --user set-environment RACHI_SESSION=1' $session_env \
        && grep -qxF 'ExecStop=/usr/bin/systemctl --user unset-environment RACHI_SESSION' $session_env \
        && grep -qxF 'PartOf=rachi-session.target' $session_env && grep -qxF 'Before=graphical-session.target' $session_env \
        && grep -qxF 'WantedBy=rachi-session.target' $session_env"
for file in rachi-session.target rachi-session-env.service; do
    expect "the rachi package installs $file as a user unit" \
        grep -qF "to = \"/usr/lib/systemd/user/$file\"" "$rachi_files"
done
expect "the niri package links rachi-session.target into niri.service.wants" \
    grep -qF 'ln -s ../rachi-session.target "$pkgdir/usr/lib/systemd/user/niri.service.wants/rachi-session.target"' "$niri_package"
expect "the live image wants the notifier in the session target" \
    test -L distributions/arch/iso/rachios/airootfs/etc/systemd/user/rachi-session.target.wants/rachi-notifyd.service
expect "the live image has nothing left in graphical-session.target.wants" \
    test ! -e distributions/arch/iso/rachios/airootfs/etc/systemd/user/graphical-session.target.wants
for unit in rachi-mod-shell-rachi/rachi-shell notify/rachi-notifyd lock/rachi-idle launcher/rachi-launcherd \
    agentctl/agentctld plugin/rachi-plugin@; do
    expect "$unit.service hangs on rachi-session.target" \
        grep -qxF 'WantedBy=rachi-session.target' "distributions/arch/packaging/$unit.service"
done
expect "no unit of ours names graphical-session.target in [Install]" \
    bash -c "! awk '/^\[Install\]/ { in_install = 1; next } /^\[/ { in_install = 0 } in_install' \
        distributions/arch/packaging/*/*.service distributions/arch/packaging/rachi/*.target | grep -q graphical-session.target"

# The shell package: the configuration of apps/rachi-shell beside its manifest, and no program.
shell_package=distributions/arch/packaging/rachi-mod-shell-rachi/PKGBUILD
shell_source=apps/rachi-shell
expect "the package is named rachi-mod-shell-rachi" grep -qxF 'pkgname=rachi-mod-shell-rachi' "$shell_package"
expect "the shell package depends on rachi and quickshell" grep -qxF 'depends=(rachi quickshell)' "$shell_package"
expect "the shell package installs the manifest where rachi-module reads it" \
    grep -qF '"$pkgdir/usr/share/rachi/modules/shell/rachi.toml"' "$shell_package"
expect "the shell package installs the configuration to /usr/share/rachi/shell" \
    grep -qF '"$pkgdir/usr/share/rachi/shell/$file"' "$shell_package"
expect "the shell package takes the entry and the modules, nothing else" \
    grep -qF 'find shell.qml Rachi -type f' "$shell_package"
expect "the shell package installs no program" bash -c "! grep -q 'usr/bin' $shell_package"
expect "the shell manifest exists" test -f distributions/arch/packaging/modules/shell/rachi.toml
shell_unit=distributions/arch/packaging/rachi-mod-shell-rachi/rachi-shell.service
expect "the shell package installs its unit for the user manager" \
    grep -qF '"$pkgdir/usr/lib/systemd/user/rachi-shell.service"' "$shell_package"
expect "the unit runs Quickshell with the packaged configuration" \
    grep -qxF 'ExecStart=/usr/bin/quickshell --no-duplicate -p /usr/share/rachi/shell' "$shell_unit"
expect "the unit tells Qt where the modules beside the entry are" \
    grep -qxF 'Environment=QML_IMPORT_PATH=/usr/share/rachi/shell' "$shell_unit"
expect "the unit belongs to the graphical session and hangs on our session target" \
    bash -c "grep -qxF 'PartOf=graphical-session.target' $shell_unit && grep -qxF 'WantedBy=rachi-session.target' $shell_unit"
expect "the shell package enables nothing" \
    bash -c "! grep -q -e 'install=' -e 'systemctl' -e '\.wants' -e 'ln -s' $shell_package"
expect "rachi does not ship the shell manifest or the shell" \
    bash -c "! grep -q -e 'modules/shell' -e 'apps/rachi-shell' -e 'share/rachi/shell' $rachi_files"
expect "build-package.sh hands the shell's files to the package" \
    grep -qxF 'cp -r apps/rachi-shell "$work/repo/apps/rachi-shell"' scripts/build-package.sh
expect "the shell has its entry" test -f "$shell_source/shell.qml"
shell_files="$(cd "$shell_source" && find shell.qml Rachi -type f | sort)"
expect "what the shell package takes is QML and qmldir files only" \
    bash -c "! grep -vE '(\.qml|/qmldir)\$' <<< '$shell_files'"
# A module the entry or another module imports must be in the package, with its qmldir.
while read -r module; do
    expect "the module $module is in the package" grep -qxF "$(tr . / <<< "$module")/qmldir" <<< "$shell_files"
done < <(grep -rhoE '^import Rachi\.Shell\.[A-Za-z0-9.]+' "$shell_source/shell.qml" "$shell_source/Rachi" | sed 's/^import //' | sort -u)
while read -r qmldir; do
    while read -r file; do
        expect "$qmldir names a file that exists: $file" test -f "$shell_source/$(dirname "$qmldir")/$file"
    done < <(awk '$NF ~ /\.qml$/ { print $NF }' "$shell_source/$qmldir")
done < <(grep '/qmldir$' <<< "$shell_files")

# The shell imports `Rachi.Ui` and fills its `Theme` from the base theme: both must be in the package, or the
# shell does not start (it ends with 78, and the unit does not start it again).
expect "the shell package installs Rachi.Ui beside the shell's modules" \
    grep -qF '"$pkgdir/usr/share/rachi/shell/Rachi/Ui/$file"' "$shell_package"
expect "the shell package builds the base theme where rachi theme show reads it" \
    grep -qF '"$RACHI_PROGRAMS/rachi" theme build --tokens "$RACHI_LAYER/../../design/tokens" --out "$pkgdir/usr/share/rachi/theme"' "$shell_package"
expect "build-package.sh hands Rachi.Ui to the package" \
    grep -qxF 'cp -r qml/Rachi/Ui "$work/repo/qml/Rachi/Ui"' scripts/build-package.sh
expect "build-package.sh hands the design tokens to the package" \
    grep -qxF 'cp -r design/tokens "$work/repo/design/tokens"' scripts/build-package.sh
expect "Rachi.Ui has its qmldir and the Theme interface" \
    bash -c "test -f qml/Rachi/Ui/qmldir && grep -qxF 'singleton Theme 1.0 Theme.qml' qml/Rachi/Ui/qmldir"
expect "the shell fills the theme through its packaged adapter" \
    grep -qxF 'import Rachi.Shell.Theme' "$shell_source/shell.qml"
expect "the unit does not start a shell without a theme again" \
    grep -qxF 'RestartPreventExitStatus=78' "$shell_unit"
expect "the theme adapter ends with the code the unit knows" \
    grep -qF 'property int refusedExitCode: 78' "$shell_source/Rachi/Shell/Theme/ThemeHost.qml"

# The components of `Rachi.Ui`: every file its qmldir names is one the package takes (a .qml directly in the
# module directory), and the icon set goes with its licence.
while read -r file; do
    expect "Rachi.Ui names a file the package takes: $file" bash -c "test -f 'qml/Rachi/Ui/$file' && [ '$(dirname "$file")' = . ]"
done < <(awk '$NF ~ /\.qml$/ { print $NF }' qml/Rachi/Ui/qmldir)
for component in Icon BarPanel; do
    expect "Rachi.Ui has the component $component" grep -qxF "$component 1.0 $component.qml" qml/Rachi/Ui/qmldir
done
expect "Rachi.Ui has the icon set the Icon draws from" grep -qxF 'singleton IconSet 1.0 IconSet.qml' qml/Rachi/Ui/qmldir
expect "the icon set carries its licence notice" grep -qF 'ISC License. Copyright (c)' qml/Rachi/Ui/IconSet.qml
expect "the icon set loads nothing at run time" bash -c "! grep -qE 'source: *\"(file|http|https|qrc):' qml/Rachi/Ui/Icon.qml"
expect "the shell package installs the licence of the icon set" \
    grep -qF 'install -D -m 644 "$RACHI_LAYER/../../design/icons/lucide/LICENSE" "$pkgdir/usr/share/licenses/$pkgname/LICENSE.lucide"' "$shell_package"
expect "build-package.sh hands the icon set's licence to the package" \
    grep -qxF 'cp -r design/icons "$work/repo/design/icons"' scripts/build-package.sh
expect "the icon set's licence is in the repository" test -s design/icons/lucide/LICENSE

# The shell asks `rachi i18n show` for its texts: the catalogs must be in the package, whole in both languages.
expect "the shell package checks its catalogs before it ships them" \
    grep -qF '"$RACHI_PROGRAMS/rachi" i18n check --dir "$shell/i18n"' "$shell_package"
expect "the shell package installs the catalogs where rachi i18n show reads them" \
    grep -qF '"$pkgdir/usr/share/rachi/i18n/$file"' "$shell_package"
shell_catalogs="$(cd "$shell_source/i18n" && find . -type f -printf '%P\n' | sort)"
expect "the shell's catalog directory holds .ftl files only" \
    bash -c "! grep -vE '^[A-Za-z-]+/[a-z-]+\.ftl\$' <<< '$shell_catalogs'"
for language in en ru; do
    expect "the shell has its $language catalog" grep -qxF "$language/shell.ftl" <<< "$shell_catalogs"
done
expect "the shell fills its texts through its packaged adapter" \
    grep -qxF 'import Rachi.Shell.I18n' "$shell_source/shell.qml"
expect "Rachi.Ui has the I18n interface" grep -qxF 'singleton I18n 1.0 I18n.qml' qml/Rachi/Ui/qmldir

# The live image: what runs the shell and the lock, and the fonts of the design tokens.
image_packages=distributions/arch/iso/rachios/packages.x86_64
for package in quickshell qt6-declarative qt6-wayland qt6-svg pam \
    inter-font ttf-jetbrains-mono ttf-nerd-fonts-symbols ttf-nerd-fonts-symbols-mono noto-fonts; do
    expect "the live image has $package" grep -qxF "$package" "$image_packages"
done
# The stand-ins stay until what replaces each of them is accepted.
for package in fuzzel swaybg swaylock; do
    expect "the live image keeps the temporary $package" grep -qxF "$package" "$image_packages"
done
# Notifications are taken by rachi-notifyd alone: no list installs the temporary daemon.
for list in "$image_packages" distributions/arch/adopt/packages.txt crates/install-plan/src/plan.rs; do
    expect "$list names no mako" bash -c "! grep -qw mako $list"
done
# A session without `shell.bar` has no bar (spec 01.7): no list brings a bar of another project.
for list in "$image_packages" distributions/arch/adopt/packages.txt crates/install-plan/src/plan.rs; do
    expect "$list names no bar of another project" bash -c "! grep -qiE 'waybar|polybar|yambar|eww' $list"
done
expect "no package of the live image is named twice" \
    bash -c "! grep -vE '^(#|\$)' $image_packages | sort | uniq -d | grep -q ."
# Our own packages are no package of the distribution: iso-build.sh adds them from --packages.
expect "the list of the live image names none of our packages" bash -c "! grep -qE '^rachi' $image_packages"
expect "iso-build.sh installs our packages on the live system" grep -qF '>> "$work/profile/packages.x86_64"' scripts/iso-build.sh
expect "the adopt fixtures are made without the shell package" \
    grep -qF 'scripts/build-package.sh /tmp/target/release /tmp/packages rachi rachi-mod-wm-niri' .github/workflows/iso.yml

# Every program the package ships is built wherever the package is made; agentctl
# is a workspace of its own and has its own build line.
programs="$(sed -n '/^\[\[program\]\]/{n;s/^name = "\(.*\)"$/\1/p}' "$rachi_files")"
expect "files.toml lists programs" test -n "$programs"
for program in $programs; do
    [ "$program" = agentctl ] && continue
    manifest="$(grep -lx "name = \"$program\"" tools/*/Cargo.toml crates/*/Cargo.toml | head -1)"
    expect "the program $program belongs to a crate" test -n "$manifest"
    crate="$(sed -n 's/^name = "\(.*\)"$/\1/p' "$manifest" | head -1)"
    for build in scripts/ci-build-image.sh .github/workflows/iso.yml scripts/vmtest-prebuild.sh \
        distributions/arch/packaging/rachi/README.md; do
        expect "$build builds $crate for $program" grep -qE -- "-p $crate( |\\\\|\$)" "$build"
    done
done

[ "$failures" = 0 ] || { echo "$failures failed" >&2; exit 1; }
