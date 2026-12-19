# rachi-vmtest

The VM test harness: one interface to a test machine, whichever hypervisor runs it, and an
agent inside the guest. A scenario is an ordinary Rust test that boots something and asks the
guest what happened; `tools/rachi-vm` is the same interface as a command.

## What is inside

| Part | For |
|---|---|
| `Machine` | the interface: `start`, `power_off`, `cut_power`, `wait_off`, `eject_image`, `agent`, `console`, `screenshot`, `press`, `type_text`, `click` and `click_at` (the pointer put in the middle of its area, or at a given part of it, and its left button; QEMU only), `snapshot`, `restore`, `delete`, `plan` |
| `machine(hypervisor, spec)` | the factory: the one place that knows which adapters exist |
| `MachineSpec` | the machine, described once for every hypervisor: its firmware, one disk, optionally a second read-only one (`read_only_disk`: a raw host file, attached read-only, never copied or saved; QEMU gives it the serial `fixtures`, so the guest finds it at `Machine::guest_read_only_disk`, `/dev/disk/by-id/virtio-fixtures`; the VirtualBox adapter refuses to start with one, as it cannot attach a raw image read-only without a writable converted copy), a drive, memory, CPUs. `firmware` is a `FirmwareKind`: `Uefi`, `UefiSecureBoot` (QEMU only; VirtualBox gives plain UEFI) or `Bios` (SeaBIOS in QEMU). `QemuHost` holds what QEMU needs for it: the UEFI code and variable store files (none for the BIOS), and `volatile_disk`, which says the disk is a throw-away |
| `qemu_machine::QemuMachine` | adapter: a QEMU process driven over QMP, found again through its socket |
| `virtualbox::VirtualBoxMachine` | adapter: `VBoxManage` commands, behind the `Tool` trait so tests record them; the agent's channel is the second serial port, a socket `agent.sock` in the machine's folder |
| `keys` | key names shared by both, and their scancodes |
| `disk_prompt` | the disk passphrase prompt as the serial console shows it: `type_answer` types a passphrase and reads what became of it (`Opened`, `Refused`), `unlock` repeats a lost one within the tries the system gives and prints every repeat |
| `ShellKind`, `vmtest` | the `shell` axis of a scenario (`rachi`, `none`) and the attribute that turns one scenario into one test per value |
| `AgentClient` | the guest side: `ping`, `exec`, `read_file`, `write_file`, `poweroff` |
| `MachineConfig`, `Vm`, `Qmp` | the QEMU layer underneath: command line, process, protocol; the self-check boots a bare kernel with it |
| `protocol` | the JSON-lines protocol shared with `rachi-testagent`, and the names of the two ports it travels over |

A new hypervisor is a new adapter and one more arm in the factory; scenarios do not change.

## Scenarios

| Test | Checks |
|---|---|
| `tests/selfcheck.rs` | the harness itself: a kernel and an initramfs with the agent, on BIOS and UEFI; the guest also sees the read-only disk: its serial, `ro` set, its content, a write refused, the host file unchanged (the initramfs has no udev, so the by-id path itself is not looked at) |
| `tests/live.rs` | the live image boots to a niri session with a picture on the screen, on the firmware it was started with |
| `tests/shell.rs` `shell_packages_present` | the live image carries what the shell and the lock need, asked of the live system: `quickshell`, the Qt 6 packages, `pam`, the font packages, our three packages (`pacman -Qk` finds every file of them) and the temporary components; the files of the lock and of the shell configuration, the QML modules they import, `quickshell --version` runs; `fc-list` has every family of `design/tokens/typography.json`; `rachi module list --json` has `wm.niri` and `shell.rachi`, no shell is enabled and no Quickshell runs (the state `none`). Nothing of the working copy goes into the guest |
| `tests/shell.rs` `shell_none_boots_to_session`, `shell_rachi_boots_to_session` | the first scenario of the contract of the kind `shell`, written once as `boots_to_session` with `#[vmtest(shell = [rachi, none])]`: the live image reaches the niri session of `live`, the user manager has the session's `WAYLAND_DISPLAY` and `NIRI_SOCKET`, `rachi doctor --json`, `rachi tx list --json` and `rachi snap list --json` answer with JSON, and niri stays up. With `none` nothing is enabled: `rachi module list` has no enabled shell, no Quickshell runs for 15 s and `rachi-shell.service` is at rest. With `rachi` the module is enabled by `rachi module enable shell.rachi` and its unit by `systemctl --user enable --now rachi-shell.service`: the unit is active, the same Quickshell runs the packaged configuration for 15 s and niri lists its layer `rachi-shell`. |
| `tests/session.rs` `session_units_stay_in_our_session` | the three facts of systemd ADR-0069 stands on, on the live image, before any unit of ours moves (M9 T94a). The packaged units are used: `rachi-session.target` (`BindsTo=`, `After=graphical-session.target`) and `rachi-session-env.service` (oneshot, part of the target, before `graphical-session.target`, sets and unsets `RACHI_SESSION` with `systemctl --user set-environment`/`unset-environment`) of `rachi`, and the link `niri.service.wants/rachi-session.target` of `rachi-mod-wm-niri`. Laid by hand under `/etc/systemd/user`: a probe unit wanted by the target and a rival wanted by `graphical-session.target` with the drop-in of spec 02.6 (`After=rachi-session-env.service`, `ConditionEnvironment=!RACHI_SESSION`). Each new session ends the old one with `niri msg action quit` and starts greetd's initial session again. With the link: target and probe active, `RACHI_SESSION=1` in `show-environment`, the rival inactive with `ConditionResult=no` and not failed (fact 2); the target stopped, the variable is gone. The target masked in the user's `~/.config/systemd/user`: the target, the probe and the unit of the variable inactive, no variable, the rival active (fact 1). No mask and the packaged link removed: the same (fact 3). Each failed assertion names its fact and prints `systemctl --user show` of the four units, `show-environment` and the manager's journal about them. What upstream `niri-session` does around this (read from `resources/niri-session` and `resources/niri.service` of niri, tag v26.04 and `main`): it imports the whole login environment into the user manager (`dbus-update-activation-environment --systemd --all`, before that `systemctl --user import-environment`), starts `niri.service` (`BindsTo=`, `Before=graphical-session.target`) and waits for it, then starts `niri-shutdown.target` (conflicts with `graphical-session.target`) and unsets only `WAYLAND_DISPLAY DISPLAY XDG_SESSION_TYPE XDG_CURRENT_DESKTOP NIRI_SOCKET`: `RACHI_SESSION` is unset by the unit that set it, when the target stops. NOT RUN yet: compiled only, its first run is the next one of CI |
| `tests/lock.rs` `shell_none_lock_client_crash`, `shell_rachi_lock_client_crash` | the lock screen on the live image, written once as `lock_client_crash` with `#[vmtest(shell = [rachi, none])]` (the lock is in the package `rachi` and works without a shell); the session user gets a throw-away password in the guest and every password is typed on the machine's keyboard, so it goes through the lock surface, the bridge, the checking child and the real PAM stack. A terminal open before the lock writes every key it gets to a file. `rachi lock` answers `locked`; then, each time: the unit runs Quickshell on the lock's configuration, the compositor turns a second lock client (`swaylock`) away, and typed keys do not reach the terminal. The lock's Quickshell is killed: the unit starts it again and it holds the lock. A wrong password is counted and opens nothing; the checking child killed while it checks is a counted failure; the bridge alone killed is started again by the lock with the count kept; the right password then ends the lock, clears the count, and the terminal got nothing that was typed while locked. Locked again, three wrong passwords begin the pause of 5 minutes; the lock is killed, and after the restart the record is the same and the right password opens nothing. A picture before the lock and one after the unlock go to `VMTEST_SCREENSHOT_DIR`; there is none of the locked screen, as niri takes no screenshot while locked and QEMU cannot dump a 3D card |
| `tests/lock.rs` `shell_none_session_binds`, `shell_rachi_session_binds` | written once as `session_binds` with the shell axis: the session configuration of niri (spec 08.1) and a few of its generated binds. The home of the session user has `~/.config/niri/config.kdl` equal to the template of the package the link `~/.config/rachi/defaults` and a non-empty `~/.config/niri/rachi-wm.kdl` with the bind `Mod+Return`, laid by `rachi-niri-config.service` (asked of the user's service manager: result `success`, exit status 0), and `niri validate` of the image accepts the file. Pressed on the machine's keyboard: `Mod+2` and `Mod+1` go to the second workspace and back, `Mod+Return` opens a second terminal that gets the focus and `Mod+Q` closes it, `Mod+Ctrl+L` starts the lock (the unit runs, `rachi lock` says `locked`, the compositor turns a second lock client away and keys do not reach the terminal). niri's own default configuration has none of the three last binds, so they also say which configuration niri read |
| `tests/lock.rs` `shell_rachi_lock_shell_crash` | with `shell.rachi` enabled and the session locked, the shell's Quickshell is killed: the lock process is the same one, the session is locked as above, the unit brings the shell back behind the lock, and the right password opens the session. |
| `tests/lock.rs` `shell_none_lock_attempt_backoff`, `shell_rachi_lock_attempt_backoff` | the growing pause, with wrong passwords typed on the keyboard: the 3rd wrong password in a row writes a pause of about 5 minutes into the record, the 5th about 15, the 7th and the 9th about 20, and the wrong password before each of them begins none; the right password during the first pause opens nothing and changes nothing; after the last pause it opens the session and clears the count. The scenario does not wait out a pause of minutes and has no faster clock (the guest's `CLOCK_BOOTTIME` cannot be moved under KVM, and the lock has no switch for tests): it rewrites the end of the pause in the record to five seconds ahead as the session user and kills the bridge, so the lock starts one that reads the record, closes the input for those seconds and opens it by its own clock. So run for real: the end written for every rung, a pause taken up from the record, its end by the clock, the count carried over a pause. Not run: a bridge keeping the input closed for the whole of the minutes it wrote (the pure ladder has unit tests for that) |
| `tests/lock.rs` `shell_none_session_lock_password_isolation`, `shell_rachi_session_lock_password_isolation` | while locked, what another process of the same user finds to send a password to. Read as root: the bridge's standard input and output are anonymous pipes held by the lock's Quickshell and the bridge only; the child's input is an anonymous socket only it holds; of all sockets with a name the three processes hold, the bridge has `lock.sock` and Quickshell its own control socket; no FIFO; no bus name on either bus. Asked as the user: `lock.sock` (with the image's Quickshell as the client) answers `lock.state` with `locked: true` and refuses `lock.check`, `lock.unlock`, `lock.event` as requests and a subscription to `lock.check`; `/proc/<pid>/fd/0`, `fd/1` and `mem` of the bridge and of the child cannot be opened for reading or writing; a second `rachi-lock-bridge` beside the running one exits with 1; `systemctl --user stop rachi-lock.service` leaves the session locked (keys do not reach the terminal) and `rachi lock` brings the lock back; after three wrong passwords the record is removed, then replaced by a clean one, and the right password still opens nothing. What the scenario does not claim is in `tools/rachi-lock-bridge/README.md`, "What another process of the user can still do" |
| `tests/idle.rs` `shell_none_session_lock_idle`, `shell_rachi_session_lock_idle` | written once as `session_lock_idle` with `#[vmtest(shell = [rachi, none])]`: the idle daemon on the live image, `rachi-idle.service` started in the user's session by the scenario (nothing enables it yet) with a `power.toml` of a few seconds in the guest. With every timeout `0` nothing locks. While a client holds a Wayland idle inhibitor (a window of the image's Quickshell with `IdleInhibitor`) a changed file with `lock_s = 10` locks nothing; once the window is gone, a key typed before the time is up postpones the lock, which then comes about ten seconds after the key, taken by the same daemon process (the file was read without a restart). Locked is seen as in `lock.rs` but without asking `rachi lock`: the daemon's journal line says its lock is confirmed, the compositor turns a second lock client away and keys do not reach the terminal. After `screen_off_s` the kernel says every connected output is off (`dpms` of the connector), still locked; a key switches them on, still locked; the session user's password opens the lock the daemon took |
| `tests/idle.rs` `session_lock_logind` | `loginctl lock-session` of the user's session: the daemon says in the journal that the lock asked by logind is confirmed, the session is locked as above, and the password opens it |
| `tests/idle.rs` `shell_none_session_lock_before_sleep`, `shell_rachi_session_lock_before_sleep` | written once as `session_lock_before_sleep` with the shell axis. logind runs with the limit of the package's drop-in (`InhibitDelayMaxUSec` is 15 s). `systemctl suspend` in the guest, with the kernel's test sleep (`/sys/power/pm_test` = `freezer`: logind, its inhibitors, `PrepareForSleep` and the kernel's entry into and exit from the sleep are real, but only the processes are frozen and the kernel comes back by itself after five seconds; a guest of QEMU with the 3D card did not come back from a full sleep). The daemon's journal line `the lock before sleep locked after N ms` is earlier than the kernel's `PM: suspend entry`, and the session is locked after the wake-up and opened by the password. Then the lock is made to take eight seconds (`ExecStartPre=sleep 8` in a drop-in of the user), longer than logind waits by itself and shorter than `rachi lock` may take: the daemon's line is still earlier than the kernel's entry into the sleep, logind does not say its inhibitor timeout is reached, the daemon does not say the machine slept before the lock, and the session ends locked. Last, a unit that takes seventeen seconds to start, slower than the limit: the kernel enters the sleep before the lock is confirmed, logind says its inhibitor timeout is reached, the daemon says the machine slept before the lock was confirmed, and the session is locked after the wake-up |
| `tests/idle.rs` `kit_idle_ac_battery` | the kernel's `test_power` module takes the mains away and gives them back, upower's `OnBattery` follows; both of its mains supplies go and its battery discharges; with `[ac] lock_s = 0` and `[battery] lock_s = 6` nothing locks on mains, the session is locked seconds after the switch to the battery, and after the switch back and the password nothing locks it again |
| `tests/plugin.rs` `shell_none_plugin_permission_denied`, `shell_rachi_plugin_permission_denied` | written once as `plugin_permission_denied` with the shell axis (a plugin service needs no shell). Two fixture plugins are laid out where a package lays a plugin, installed with `rachi plugin install` and enabled with `rachi plugin enable` by the session user; one declares `ipc` and `polkit` rights, the other none. Their service (`tests/fixtures/plugin-probe/run`) runs the scripts the scenario leaves for it, so every request comes from inside the unit of a plugin. Installed is not started, enabled is active, disabled is stopped. The unit's profile is read in the process: `NoNewPrivs` is 1, no internet or netlink socket, no `sudo`, and the home directory (the overrides of `rachi`, the plugin's own manifest and receipt, the journal of refusals, the list of enabled plugins, the user's units), `/usr`, `/etc` and the control groups cannot be written (each result is read from the service's private `/tmp` through `/proc/<pid>/root`, not from the journal). Row `ipc`, against `rachi-wmd` of the working copy: with `wm.read` declared `rachi wm state` exits 0, without it 3 (`auth.required` naming the plugin and the right), and `rachi doctor --json` has `plugin.permission_denied`; the same for `wm.focus` and a subscription as lines on the socket. Row `polkit`, against the image's own `rachi-inputd` (a system daemon with the gate in front of polkit, ADR-0066; a polkit rule of the scenario allows `org.rachi.input.configure` to everybody, and the call withdraws a consent nobody gave): the declared action passes, the undeclared one is refused with the envelope of code 3, the doctor of the user has the finding from `/var/lib/rachi/plugin-denials/<uid>.json`, and that file is root's, read by the user, not read by `nobody`, not written or removed by the user. Not run yet on an image that has the gated daemon. The plugin without rights then names the other plugin in its request, changes its environment and session, leaves a child behind, and tries to move into another control group and into the unit of the other plugin: all refused. A child of it connects and exits, so that the socket names a process nobody can look up: refused. The ways out of the unit are closed: `systemd-run --user` (it would run `rachi wm state`, write into the overrides of `rachi` and call the polkit action as a program that is no plugin), the socket of the compositor (`niri msg`), the runtime directory of the user through `/proc/<pid>/root` of the daemon, and the user's manager through the system's (`systemd-run --machine=<user>@.host --user`). The service sees `rachi` alone in its runtime directory. With `shell = rachi` the scenario prints how often the shell started `rachi plugin loads` in 20 s (not judged). Last, an update to a version that declares `wm.read` makes the same request pass while `wm.focus` stays refused |
| `tests/surfaces.rs` `shell_none_shell_smoke`, `shell_rachi_shell_smoke` | written once as `shell_smoke` with the shell axis; process level only, no picture is looked at. A fixture plugin with a service and no rights is installed and enabled by the session user. With `rachi`: every output niri draws on has exactly one layer surface of the namespace `rachi-shell` and exactly one of `rachi-bar`. The main process of the plugin's unit, seen alive and running `rachi` right before, is killed with `SIGKILL`: niri and the user's service manager are the same processes (pid and start time), logind has the same active Wayland session, `graphical-session.target` is active and niri answers; the shell is the same Quickshell process and keeps its surfaces; the unit runs again with another process (`NRestarts` counted). Then the shell's Quickshell, seen alive the same way, is killed: the session is the same again, the plugin service is the same process, `rachi-shell.service` brings one Quickshell back and every output has its surface again. With `none` only the part about the plugin service runs (such a service needs no shell, 05.3, so its death must not take the session down there either), and no layer of a shell appears; the session has no bar at all (spec 01.7): for 5 s niri has no layer surface of any program, the bar the image once carried is no package and no process, and the session configuration starts no program; killing the shell means nothing where none runs. With either shell state the two daemons of the base are checked last: `rachi-notifyd.service` and `rachi-launcherd.service` are at rest (nothing enables them yet), are started, each serves its socket, the session bus names `rachi-notifyd` as the notification server, a notification sent over the bus is in `rachi notify list`, and `rachi notify dnd on` turns do not disturb. NOT RUN with the daemons yet: compiled only. |
| `tests/surfaces.rs` `shell_none_two_outputs_are_listed_by_wm_outputs`, `shell_rachi_two_outputs_are_listed_by_wm_outputs` | the harness for scenarios about several outputs (`bar_multi_monitor`), written once with the shell axis. The machine's card has two displays (`MachineSpec::outputs = 2`): the kernel has two connectors, a monitor on the first. `rachi-wmd` of the working copy runs in the session and `rachi wm state --json` is what lists the outputs: one at first, the same one niri draws on. The second connector is forced on through the kernel (`/sys/class/drm/<connector>/status`, then a change event of the card with `udevadm trigger`: the kernel takes a forced state without telling anybody), which for niri is a monitor plugged in: `rachi wm state` lists both, enabled and at different positions, the same two as niri. It is pulled out again: one is listed. With `rachi` the shell has exactly one surface and exactly one bar (a layer surface of the namespace `rachi-bar`) on every listed output at each step, on the one plugged in while it ran too, and a shell killed and started again by its unit with two outputs there finds both. The bar keeps its zone free on both outputs: a terminal is opened on each, the shell is stopped and the tile of each grows by 40 px (the default bar: `islands`, size `m`), the shell is started and each is back at its height. Then the island (D-007) on the same two windows. First the pointer is proved: a press of the hypervisor's pointer (`Machine::click_at`) on the window of each output must give that output the focus (`== a press on the window of ...`), or the scenario stops there with the point it used. The area of the pointer is every output together: QEMU hands an `input-send-event` with no device to its USB tablet as it is, 0 to 0x7fff on each axis, and niri lays an absolute pointer that is not a tablet tool over the rectangle that holds all outputs (`map-to-output` of `input { tablet }` is for tablet tools and does not apply). Then the bar of each output is found (`find_the_bar`), because where it is put is the compositor's word: the layer surfaces of other programs on the output are listed first (`niri msg --json layers`, every namespace that does not begin with `rachi-`), and the pointer presses the middle of the output's width every 6 px down from its top until the shell's journal has one more line `island: a press on the bar of <output>`; the islands are pressed that far down from then on (`== the bar of ... is N px down its output`). The session configuration of `rachi-mod-wm-niri` starts no program, so the constant `FOREIGN_BAR_IS_KNOWN` is false and a layer surface of another program in a session of the shell fails the scenario there (while niri's own default configuration started a bar of another project in every session, the constant was true and the run printed a KNOWN GAP). Then the pointer presses the end island of the first output, which opens the section `controls`: a layer surface of the namespace `rachi-island` on that output, no tile moved. When the end island has nothing to show in the machine it is not on the bar and the central island holds its sections; the scenario says which it found (`== the end island of ...`) and presses that one. A press inside (on the header) keeps it; Escape after a press inside closes it; a press on the window after a press inside closes it; an island pressed on the second output is there and no output has two. When an island does not open, what the shell wrote to the journal about its islands, sections and sources is printed (`== the shell said:`). When the central island does not open either, the scenario fails after it has printed how far a press gets (`where_the_presses_go`): the versions of niri, Quickshell, Qt and libinput in the image and every layer surface niri lists (`== press probe: ...`); what a strip of another Quickshell on the layer of the bar (`apps/rachi-shell/tests/press-probe-layer.qml`, along the lower edge, started with `WAYLAND_DEBUG=client`) was sent as `wl_pointer` events and what its `MouseArea` and `TapHandler` saw of two presses, the first with the pointer coming from elsewhere, the second with it at rest there; the same events in the journal of the shell started again with `WAYLAND_DEBUG=client` and pressed on a window and twice on its central island, beside its own lines `island: a press on island ...` (`== the bar with its protocol: ...`); and a picture of the output (`island-not-opened.png` in `VMTEST_SCREENSHOT_DIR`). Events at the strip and no line of its items: Qt in the image loses them. Lines of its items, and events at the bar without a line of the shell: the bar's own items lose the press. No event at the bar while the strip has them: the compositor gives that point to something else, which the list of layer surfaces and the picture show. A second press that arrives where the first did not: the press needs the pointer to be there first. This part is NOT RUN either. What Escape and a press on a window do to an island never pressed inside is printed (`== island before a press inside: ...`) and not asserted. The island part with the real sections is NOT RUN: it compiles, its first run is the next one of CI. With `none` the same lists are asserted (they are the window manager's and may not depend on a shell), no output has a surface or a bar of a shell, and no window is opened: there is no zone to measure. Nothing is asserted about how a surface looks. NOT RUN since the bar was added (M9 T57): the scenario compiles, its first run is the next one of CI |
| `tests/surfaces.rs` `notifications_end_to_end` | notifications in a live session with `shell.rachi`, through the centre (D-008, the default placement). A real `notify-send` (libnotify of the image) sends over the session bus to `rachi-notifyd`; what the shell did is read from its journal. One without actions is an event on the face of the central island; one with an action opens the centre into its card, which says where it and its first action are (`AlertSection`); the machine's pointer rests on the card, which outlasts its 6 s under it, a picture is taken (`notifications_centre_card.png`), and a press on the action is the key `notify-send` prints before it ends. The bind Mod+Ctrl+Alt+Comma turns do not disturb on (`rachi notify dnd`): a normal one is held (no event, `held` in `rachi notify list`), a critical one opens the centre. Mod+Alt+Comma dismisses the last one (the critical card closes), Mod+Shift+Comma all of them (two `notify-send` that waited end), Mod+Ctrl+Alt+Comma turns do not disturb off. The keys are pressed on the machine's keyboard, the binds are not read from a file |
| `tests/frame.rs` `shell_rachi_ui_frame_budget` | `ui_frame_budget`, the part of CI: an input gets its frame within 50 ms at the effect level `none`, drawn by llvmpipe. The probe (`apps/rachi-shell/tests/FrameProbe.qml` on a layer of its own Quickshell, laid into the guest by the test binary; no package has it) changes colour when the machine's pointer clicks it. Measured, in the guest's clocks: from the kernel's stamp of the pointer event (carried by the event) through libinput, niri, Qt's handler, the scene graph and llvmpipe to the commit of the frame with the change, and on until the window commits the frame after it, which Qt holds back until niri has sent the frame callback of the first: the end lies after the compositor took the change into a frame of the output. NOT measured: the way from the hypervisor to the guest's kernel, any scan-out (a virtual display has none), and an item inside the shell's own process (the placeholder shell takes no input). Three runs (a new Quickshell each) of 35 clicks; the first 5 of a run are warm-up; of the 30 counted the value 90 % stay within is the run's, and the middle one of the three runs is compared with 50 ms. The level is set with `rachi ui effects --set none` and read back; a renderer that is not llvmpipe fails the scenario (`VMTEST_FRAME_ANY_RENDERER=1` measures all the same, for a look on a machine with a GPU). Measured twice in one machine: with no shell (what niri, Qt and llvmpipe cost alone: the state `none`, so it has no machine of its own on the axis), then with `shell.rachi` enabled. **The other half of `ui_frame_budget`, the cold start of `rachi-hub` within 800 ms, is NOT RUN: `rachi-hub` does not exist.** The scenario and `scripts/vmtest-live.sh` print that line; it is not a pass |
| `tests/install.rs` `install_erase_uefi` | the installer puts a system on an empty disk from the test answers; it boots from the disk to a niri session, on the planned subvolumes, with no failed unit |
| `tests/install.rs` `install_first_login` | the first login of an installed system, with the 3D card: the user's session comes up by itself, `rachi-mod-wm-niri` and `rachi-mod-shell-rachi` are installed, the home has `~/.config/niri/config.kdl` and a generated `~/.config/niri/rachi-wm.kdl` with `Mod+Return`, `rachi module list` has `shell.rachi` enabled (by the installer), `rachi-shell.service` of the user is active with nothing done in the session, and every output has the shell's surface and its bar, as in `shell_smoke`; no unit failed. The firmware does not matter to it: CI runs it once, in the shard that installs on SeaBIOS. NOT RUN yet: it compiles, its first run is the next one of CI |
| `tests/install.rs` `install_erase_bios` | on SeaBIOS, whatever the run is on: the table is the loader's partition, `RACHI_BOOT` and the root; with the image taken out the machine starts from its disk through Limine; the kernel and the initramfs are files on the vfat `/boot`; `/proc/cmdline` is the menu entry's line, the spare menu is the same file, `resume_offset` is the swap file's; the record says `firmware = "bios"`; `rachi state` (built from the working copy, `VMTEST_RACHI`) says the scheme is `bios` and `rachi doctor` has no critical finding |
| `tests/install.rs` `install_resume_bios_initramfs` | on SeaBIOS: the installer is killed while the initramfs is built, `--resume` skips what was done and finishes; the installed system installs the kernel package again (the hook writes both files on `/boot`, the menus are untouched) and starts again from its disk |
| `tests/install.rs` `install_hibernate_resume` | the swap file is as large as the memory and in use, the kernel was told to resume from where it starts; the machine hibernates, and after the passphrase it is the same boot with a process from before and the same session; on a machine without the 3D card (see Notes) |
| `tests/install.rs` `install_secure_boot` | on a Secure Boot build of OVMF in Setup Mode (`VMTEST_OVMF_SECBOOT_CODE`) the installer enrols the machine's keys; the installed system starts with Secure Boot on, its image carries the signed measurements, and an image changed after signing is not started |
| `tests/install.rs` `install_luks` | nothing but the boot partition is readable on the disk; a wrong passphrase does not open it, the right one does; the system's own journal records as many refusals as questions came again |
| `tests/install.rs` `install_resume_after_failure` | the package manager is killed in the middle of a package (after `VMTEST_KILL_AFTER` recorded ones, 30 by default); `--resume` finishes without partitioning or formatting again, and the system boots with every package whole |
| `tests/core.rs` `doctor_clean` | on a fresh installation `rachi doctor --json` is one document without a critical finding, for root and for a normal user; `rachi state --json` names the root `@`, a disk installation, no failed unit |
| `tests/core.rs` `doctor_fix_stray_image` | a file `rachios.efi.rollback-<id>` put on the boot partition (on BIOS: `vmlinuz-linux.rollback-<id>`) is found by doctor (`rollback.stray_image`) and removed by `doctor --fix`; the image the machine starts (on BIOS: the kernel, the initramfs and both menus) is byte for byte the same |
| `tests/core.rs` `tx_rollback_root` | a transaction creates, changes and deletes files in the root and writes to `/home` and `/var/log`; `rachi tx rollback` asks for a reboot and refuses changes until then; after the reboot the root is `@` with the old content, the files outside it are kept, the replaced root is a `@backup-*` with the changes, nothing is left half-way, and doctor does not call the snapshot gone back to an orphan; then a committed transaction leaves a pre/post pair, is taken back by its id and is listed as `rolled_back` before and after the second reboot, with both replaced roots kept. On BIOS the transaction also marks the initramfs (a file under `/etc/modprobe.d` and `mkinitcpio -P`): after the rollback, before and after the restart, the initramfs on `/boot` is without the mark, no side or temporary file is left, the menu and its spare copy are the same text and name the usual kernel and initramfs without a checksum, `/proc/cmdline` is the menu's line, and the kernel on the partition is the one whose modules the root holds |
| `tests/core.rs` `tx_rollback_other_kernel` | only with `VMTEST_OTHER_KERNEL=<package>`, a package `linux` of another version than the image's: a transaction installs it and is taken back at once, with no restart: the rollback works, the restart brings the snapshot's kernel with its own modules, doctor names the modules of the other kernel (`rollback.spare_modules`) and `doctor --fix` removes them; then the same transaction committed, a restart with the other kernel, the rollback by its id, and the bridge gone once the next transaction is closed. `tx_rollback_power_cut` gets the point `ExchangedKernelNotStarted` with the same variable: the cut after the exchange in the not-restarted state starts the new root with the installed kernel and its carried modules, `doctor --fix` completes, the next restart brings the snapshot's kernel |
| `tests/core.rs` `bios_loader_refuses_a_damaged_side_file` | BIOS only: the rollback is stopped after the menu was renamed, one byte of the side initramfs is changed and the power cut; the boot loader stops with its checksum message and no kernel starts (the picture goes to `VMTEST_SCREENSHOT_DIR`) |
| `tests/core.rs` `fs_contract_btrfs` | the contract tests of the snapshot trait (`rachi-snap`, `contract_btrfs`) pass as root on the guest's own snapper and btrfs, and leave no snapshot behind |
| `tests/core.rs` `tx_rollback_power_cut` | the power is cut while a rollback stands after one of four steps (the copy, the built image, the exchange of the roots, the renamed image; `VMTEST_CUT_POINTS` picks some): the system starts from `@`, `rachi doctor --fix` leaves wholly the old root (the transaction open, taken back again) or wholly the new one, and no second root, image or mount. On BIOS the points are `CopyMade`, `ImageBuilt` (the side initramfs), `SideWritten` (side kernel, initramfs and menu), `Exchanged`, `MenuRenamed`, `Finished` (usual names, side files gone, the replaced root not renamed yet) and, with `VMTEST_OTHER_KERNEL`, `KernelCopied` (the new kernel under its usual name, the old initramfs still under its own); at each the boot partition must show exactly the files of that point before the cut |
| `tests/core.rs` `tx_rollback_secure_boot` | installed in Setup Mode as `install_secure_boot`: after a rollback the machine starts with Secure Boot on and the old content, its image signed and with the signed measurements; a rollback to a snapshot without the machine's signing keys is refused and changes nothing |

The shell is an axis a scenario declares: `#[vmtest(shell = [rachi, none])]`
([rachi-vmtest-macros](../rachi-vmtest-macros/README.md), re-exported here) stands on a function that
takes a `ShellKind` and adds one ignored test per value, `shell_<value>_<function>`. `rachi` is the
module `shell.rachi`, enabled inside the scenario the way a user enables it; `none` is the state in
which no shell was ever enabled, not a module (ADR-0042). Only the scenarios of the contract of the
kind `shell` get the axis. `scripts/ci-shards.py` reads the attribute, so each generated test is in a
shard or in `LEFT_OUT`. `tests/common/session.rs` has what such a scenario needs of the session (the live one by default, an
installed system's with `wait_for_session_of`):
the user, the runtime directory, niri's socket, commands run as that user or sent to the user's
service manager, and the shell turned on the way a user does it. `tests/common/lockscreen.rs` has what the
scenarios of `lock.rs` and `idle.rs` share: the lock unit and its processes, the ways to see from outside that
the session is locked, the attempt record, typed passwords and the terminal that witnesses the keyboard.
`tests/common/plugins.rs` has what `plugin.rs` and `surfaces.rs` share: a fixture plugin laid out where a
package lays one, installed and enabled by the session user, and `rachi-wmd` of the working copy started
in the session. `tests/common/layers.rs` has what `surfaces.rs` and `install.rs` share of niri's layer
surfaces: the outputs, the surfaces of the shell and of its bars per output, and the wait for one of each
on every output.

`tests/frame.rs` also has tests that are not ignored and need no machine: the arithmetic of the budget (warm-up,
rank, the middle run, a window that was drawing) and the probe run headless by Quickshell offscreen
(`the_headless_probe_is_within_the_budget`, `a_fake_slow_frame_misses_the_budget`: the change is made 80 ms
late and the probe must report more than the budget). Headless there is no compositor and no GL (Qt Quick's software
backend), so those two say what Qt alone needs, not what a session does. Without Quickshell they skip;
`REQUIRE_QT=1` (the `qml` job of CI runs `cargo test -p rachi-vmtest --test frame`) makes the skip a failure.
Why this statistic: on the development machine (AMD Ryzen 7 7735HS, 16 threads; guest with 4, virgl on the host's
llvmpipe) a run's median was 2.9 ms, its 90 % value 3.9 ms and its worst input 5.9 ms; with the host's processor
oversubscribed three times (load 43) the medians were 15.5-19.5 ms, the 90 % values 25.5-31.5 ms and the worst
inputs 31.5-41.5 ms. The worst input of a run follows the neighbours of the runner, the 90 % value stayed well
inside the budget, and the middle one of three runs bears one spoiled run. The budget itself is never widened.

A machine may have more than one display: `MachineSpec::outputs` (QEMU: `max_outputs` of the one video
card; VirtualBox: `--monitor-count`). QEMU's off-screen display plugs a monitor into the first connector
only; the guest sees the others disconnected until a scenario forces them on through the kernel and sends
the card's change event, which the compositor takes for a monitor plugged in. niri has no means of its own to make an output in a running
session, so the second output is the hypervisor's.

The firmware is an axis, not a second set of scenarios: `VMTEST_FIRMWARE` (`uefi` by default,
`bios`, `uefi-secure-boot`) names what the machines of a run get (`tests/common`, `firmware`),
and a scenario that is about one firmware names it itself (`on_firmware`). `vmtest-live.sh`
starts the live image once per firmware of `VMTEST_FIRMWARES` (`uefi bios` by default; the
BIOS picture is `live_boots_rachios_bios.png`; empty for none) and runs the installations on
UEFI, but the two BIOS ones, which ask for SeaBIOS themselves (`live_machine_on`);
`VMTEST_INSTALL_FIRMWARE=bios` puts the others on SeaBIOS, which is how
`install_hibernate_resume` is run there. `vmtest-core.sh` runs on the firmware `VMTEST_FIRMWARE`
names: `tx_rollback_secure_boot` is left out on BIOS and
`bios_loader_refuses_a_damaged_side_file` on UEFI.

All are ignored by default: they need QEMU, firmware images and a guest. `scripts/vmtest.sh`
runs the self-check, `scripts/vmtest-live.sh <image.iso>` the live image and the
installations, `scripts/vmtest-core.sh <image.iso>` the scenarios of `tests/core.rs`, inside
the development container; a test filter may follow, and `VMTEST_INSTALLER=1` installs with
`rachi-install` built from the working copy instead of the one in the image. The installation
scenarios plant the guest agent in the installed system themselves, after the installer has
finished, so that they can ask it what happened; the installer knows nothing of it.

The scenarios of `tests/core.rs` do not install each for itself. The first one that needs a
machine installs it, plants the agent and saves the state as `installed`; the others go back
to that state (`tests/common`, `installed_machine`). `vmtest-core.sh` keeps the machines for
one run; with `VMTEST_INSTALLED=<directory>` they stay there, and a later run with the same
image starts from the saved state at once. There are three machines: `core`, `core-bios` for
a run on BIOS, and `core-secureboot` with the keys enrolled in its firmware. `rachi` is no package yet, so
`vmtest-core.sh` builds it (release) and a scenario puts it into the started system, as it
puts the contract test binary of `rachi-snap` there; `rachi` runs as the guest agent does, a
service of root without `HOME`.

`scripts/vmtest-pkg.sh <image.iso> <pkg-fixtures.img>` runs the scenarios of `tests/pkg.rs`: packages through
`rachi pkg`, its daemon as a unit of the user, the privileged helper and the real polkit. The guest has no network;
its packages come from the disk `scripts/pkg-fixtures.sh` makes, attached read only. The machine is called `pkg` and
is kept as those of `tests/core.rs` are.

| Scenario | Shows |
|---|---|
| `pkg_pacman_tx` | a package installed, updated and removed, each in a transaction; a dry run changes nothing; the helper ends by itself |
| `pkg_sync_idempotent` | a second `sync` changes nothing, with `--prune` too; only `--prune` removes |
| `polkit_pkg_denied` | nobody to ask: code 3 and nothing changed; in a terminal the password decides |
| `pkg_backend_crash_mid_install` | a backend process dies, the daemon goes on; the package manager is killed, the root is rolled back |
| `pkg_reboot_guard` | until the restart after a rollback neither `pacman` nor `rachi` changes packages |
| `pkg_module_disabled_sync` | a section of a module that is off is a warning; `--via` it is code 6, an unknown one 2 |
| `module_enable_tx` | the user's module without root; the system's only as root, taken back by a rollback |
| `pkg_all_backends` | `pacman`, `flatpak`, `mise` and `oci` each install and remove a package that works |

`scripts/vmtest-adopt.sh <fixtures-dir>` runs `tests/adopt.rs`: `rachi adopt` on a stock Arch system somebody else installed
(archinstall layout, GRUB, UEFI). No image is installed: `MachineSpec::backing_disk` makes the machine's disk a
throw-away overlay over a disk of `scripts/adopt-fixtures.sh` (`adopt-arch-btrfs.qcow2`, `adopt-arch-ext4.qcow2`), which
stays as it was. The disks carry the guest agent, so nothing is planted and no passphrase is asked. They have no `rachi`:
a scenario mounts `adopt-repo.img` (attached read only, label `RACHI_ADOPT_REPO`) on `/run/rachi-adopt-repo` and installs
`rachi` from its repository `rachi-adopt` with a temporary `pacman.conf`, as a person would; the package is built from the
same sources as the test binary. Machines are not kept between scenarios.

| Scenario | Shows |
|---|---|
| `adopt_arch_dry_run` | btrfs in archinstall's layout: an `outcome: plan` with steps of the closed list, snapshot `none`, no root snapshots and no encryption promised; every file of `/etc`, the sessions and the user's config, and `pacman -Q`, are as they were |
| `adopt_arch` | btrfs: the run, then a restart (their GRUB files untouched, the firmware starts ours first); `install.toml` says `adopted`, `rachi state` too, `rachi doctor` has no critical finding, niri and its session file are there |
| `adopt_arch_ext4` | ext4: the plan has snapshot `none`; after a run `--undo` works from the record alone and the packages and `install.toml` are as before |
| `adopt_arch_undo` | `--undo` puts back the packages and the hashes of the recorded files; then a run is cut off (QEMU killed once `pacman` runs in the step `install_packages`): after the start `adopt` says `adopt.interrupted`, `--undo` succeeds and the machine is as before |
| `adopt_bootloader_takeover` | the plan decides `takeover`; after the run `efibootmgr` has `RachiOS` first and every earlier entry after it in its order, Limine, `limine.conf`, the UKI, the last good image and the counter directory are on the ESP, their GRUB files are as they were, the three counter units are enabled; after a restart the system came up through our UKI (the `StubInfo` variable of the stub is set and `BOOT_IMAGE=` is not on `/proc/cmdline`), `install.toml` says `adopted`; the state of the counter is printed, not asserted |
| `adopt_bootloader_undo` | after a run and `--undo` the boot menu (order and entries), the names under `EFI` of the ESP and their GRUB files are as at the start, our files are gone, the counter units are not on; after a restart the system came up through GRUB (`BOOT_IMAGE=`, no `StubInfo`) |

`scripts/vmtest-agentctl.sh <image.iso>` runs `tests/agentctl.rs`: `agentctl` of the image's `rachi` package, on a fake
account. The machine is called `agentctl`; nothing of the working copy is put into it. The guest has no network, and the
image has neither `gnome-keyring` nor `python3`, so the master key is the plain file (`AGENTCTL_INSECURE_PLAIN_KEY=1`)
and the Anthropic address is a port nobody listens on.

| Scenario | Shows |
|---|---|
| `agentctl_fake_account` | as the user `rachi` (a manager of the user is running): `init` creates the store, a second one says it exists; with fake Claude Code files `add alice` makes the account active and its limits unreachable (`no connection`), and no token is in the store or the status; the daemon (a transient unit of the user) answers `status --daemon`, writes `status.json` (mode 600, no `sk-ant`) beside its socket; stopped, both are gone and no unit is failed |

`scripts/vmtest-boot.sh <image.iso>` runs the scenarios of `tests/boot.rs`: the boot counter. The machine is called
`boot` and has a watchdog (`spec.qemu.watchdog`) that resets it; a machine that is reset goes off, so a scenario waits
for that. The installer does not set the counter up yet, the scenario does.

| Scenario | Shows |
|---|---|
| `bootcount_fallback` | a sound start is confirmed and leaves a good snapshot; three starts nobody can log in after, and the fourth comes up from that snapshot, in memory, without failed units; after `rachi snap cancel` the mended root starts again |
| `bootcount_hung_boot` | a start that hangs is reset by the watchdog and was counted; a system that is up has no deadline |
| `bootcount_resume_not_counted` | more hibernations than tries, and the counter is untouched |
| `snapshot_confirm_rollback` | `rachi snap confirm` in the snapshot makes it the usual system; the broken root is kept as a backup |
| `boot_last_good_entry` | with the kernel of the usual entry spoiled, the second menu entry starts the last good system with a kernel of its own; `rachi snap confirm` heals the first entry |
| `esp_power_loss` | the power goes while the last good image is written: the usual system starts and makes the image whole |

## In CI: the `iso` workflow

The workflow (`.github/workflows/iso.yml`, started by hand) runs every scenario above, each firmware as
`scripts/vmtest-*.sh` runs it, but as many machines side by side instead of one per test file:

| Job | Does |
|---|---|
| `plan` | `scripts/ci-shards.py` reads the `#[ignore]` tests of `tests/*.rs` and prints the matrix: at most 20 shards (`SHARDS`; the free plan runs 20 jobs at once, and the jobs that prepare a run end before the shards start), balanced by the times measured in CI; a shard installs once and runs its scenarios with exact filters, so none runs twice |
| `devshell` | builds the development container once; the image is cached across runs (key: its `Containerfile`) and handed on as an artifact; every other job loads it instead of building it (`DEV_SHELL_NO_BUILD=1`) |
| `image` | builds the live image (`scripts/ci-build-image.sh`) unless the cache holds it (key: the week and a hash of the layer, the sources, the lock files and the scripts that assemble the image, not of `tests/`), and uploads it as an artifact either way: the shards never read the cache, which may evict an entry mid-run; on a miss its crates come from sccache (`~/ci/sccache`, key `sccache-image-<sha>`, restore `sccache-image-`) |
| `fixtures` | `scripts/pkg-fixtures.sh`, cached across runs by week and the hash of the script, handed on as an artifact |
| `adopt-fixtures` | `scripts/adopt-fixtures.sh` in a privileged `archlinux:base-devel` container (loop devices, `pacstrap`): two stock Arch disks as archinstall lays them out, qcow2 with GPT, a 1 GiB ESP on `/boot` as archinstall makes it and GRUB (`--removable`): `adopt-arch-btrfs` (root with `@ @home @log @pkg @.snapshots`) and `adopt-arch-ext4`; the user `rachi` (password `rachi`) in `wheel`, `rachi-testagent` and its unit enabled (the unit of `scripts/iso-build.sh --test-agent`), and `adopt-repo.img`, an ext4 (label `RACHI_ADOPT_REPO`) with the pacman repository `rachi-adopt`: the `rachi` package, the packages of `distributions/arch/adopt` (the session and the takeover tools `limine`, `systemd-ukify`; `efibootmgr` is on the stock disks) and the dependencies the stock system lacks, for a guest without network. Cached by week and a hash of the sources and the script, artifact `rachios-adopt-fixtures`; only the `vm-adopt` job, which runs the adopt shard, waits for it. `ADOPT_FIXTURES_DRY_RUN=1` prints the steps without root |
| `build` | `scripts/vmtest-prebuild.sh` in the development container: the release programs, the contract test and the test binaries, once, uploaded as an artifact; compiled crates come from sccache (`~/ci/sccache`, key `sccache-build-<sha>`, restore `sccache-build-`; by content, so the workspace's own crates hit too), cargo's downloads from `~/ci/dev-cache` (the target directory is no longer cached, it is `/tmp/target` in the container) |
| `vm` | one job per shard: the image, the container and the artifact come in, `VMTEST_PREBUILT=out/prebuilt` makes the script build nothing |
| `vm-adopt` | the same for the adopt shard (`ci-shards.py matrix adopt`): the stock disks come in instead of the image, it waits for `adopt-fixtures` and `build` only |

A scenario that is left out on purpose (a firmware it is not about, `VMTEST_OTHER_KERNEL` unset) is listed with its reason in
`LEFT_OUT` of `scripts/ci-shards.py`. `python3 scripts/ci-shards.py check` (also a step of `ci.yml`) fails when a
scenario is in no shard or in two, when a test file has no script, when there are more than 20 shards, and when a list names a scenario that is gone.
A new scenario has to be put into a shard of `SHARDS`. Locally, `scripts/vmtest-prebuild.sh <dir>` and `VMTEST_PREBUILT=<dir>` do the same
as CI; without the variable the scripts build for themselves.

## Power cuts

`tx_rollback_power_cut` stops `rachi tx rollback` between two steps from outside; the product
has no switch for it.

| Point | How the rollback is stopped there |
|---|---|
| the copy of the snapshot is made | a stand-in for `btrfs` first in `PATH`: it runs the real command and never returns from `subvolume snapshot` |
| the image of the copy is built | the same for `chroot`, which runs `mkinitcpio` |
| the roots have changed names | a watcher made of bash built-ins reads `/proc/self/mountinfo` until the running root is called `/@.next`, then sends `SIGSTOP` |
| the new image has the first one's name | the watcher sees the second image on the boot partition and then sees it gone |
| BIOS: the side files are written | the watcher sees the side menu, the last of the three to be written |
| BIOS: the menu is renamed | the watcher sees the side menu and then sees it gone |
| BIOS: the kernel is copied | the watcher sees the temporary file of the write of the usual kernel and then sees it gone |
| BIOS: the usual names hold the pair | the watcher sees the side kernel, the last file to be removed, and then sees it gone |

A stand-in stops `rachi` exactly: it waits for a command that does not end, and the stand-in
syncs first, so the disk holds the state the point names. A watcher is as fast as a loop of
built-ins: the step in flight is over when the signal lands, the next one may have begun, so
the scenario looks at the disk (the running root's name, `@.next`, the images) and fails when
the rollback is not where it was to stop. The signal may also land before `rachi` has synced
the step it just made, and the cut then finds the disk one step back (seen once: the exchange
was lost and the system came up wholly old); the scenario therefore syncs in the guest before
it cuts at these two points. Steps that are system calls without a visible trace
of their own (the record written into the copy, the exchange before its `syncfs` returns, the
backup's name before its sync) cannot be held from outside.

`Machine::cut_power` kills the QEMU process, so QEMU writes nothing out: what the guest had
flushed is in the disk file, what it had not may be gone. `power_off` asks QEMU to quit, which
closes the disk in order and keeps even writes the guest never flushed; that is no power cut.

The scenarios' disks are thrown away with their machines and run with `cache=unsafe`
(`QemuHost::volatile_disk`): a flush of the guest reaches the host's page cache and is not
forced to the host's disk. With the default cache a guest on a busy host waited minutes for
one flush (`/efi` not mounted in 90 s, journald killed by its watchdog). For a power cut made
by killing QEMU this costs nothing: the page cache of the host outlives the process, and the
order of the guest's flushes is kept. It would cost the proof only if the host itself lost
power in the middle, and then the run is lost anyway. `rachi-vm` machines keep the default.

## Notes

A Wayland compositor in the guest needs `Graphics::Gl` to draw, and QEMU then needs a render
node on the host. QEMU cannot dump the screen of that card, so such scenarios take their
screenshot inside the guest. Only `tests/live.rs` looks at a picture and asks for the card;
the machines of the other scenarios have the plain one (`-display none`), where the session
starts and the compositor draws nothing.

The off-screen display of the 3D card is `-display dbus,p2p=yes,gl=on` with nobody connected,
not `egl-headless`. With `egl-headless` QEMU 11.1 crashes (SIGSEGV in Mesa, called from
`ui-opengl.so` while the display is torn down) on every exit that is not a kill: QMP `quit`,
SIGTERM, a guest that powers off; with or without the 3D card, with a hardware or a software
renderer. Every such exit left a core dump as large as the guest's memory in use. The D-Bus
display sets EGL up the same way and exits cleanly; firmware and console screens are still
dumped through QMP.

Two things of QEMU stand in the way of hibernation, and neither is the installed system's:

- Linux refuses to hibernate on the 3D card (`virtio_gpu`: "S4 not allowed when VIRGL is
  enabled"; `systemctl hibernate` fails and the machine stays up). A scenario that hibernates
  sets `MachineSpec::accelerated_3d = false`: the session starts, the compositor draws nothing.
- The board's watchdog (iTCO) reads as running although nothing started it. Linux adopts it
  and feeds it, a kernel restored from hibernation feeds it too late, and the machine is reset
  a moment after "hibernation exit" (QMP event `WATCHDOG`, action `reset`). Every QEMU machine
  here is therefore started with `-global ICH9-LPC.noreboot=on`: the watchdog cannot reset it.

The passphrase prompt on the serial console is not the keyboard's prompt. The installed system
asks on every console (`console=tty0 console=ttyS0`), each through a process of its own; a
scenario reads the serial one and types on the keyboard. Keys pressed before the keyboard's
side has taken its terminal are dropped, and what is left, with Enter, is refused as a wrong
passphrase: the journal says `Failed to activate with specified passphrase` and the question
comes again. The prompt is printed once for a question and never drawn again, so a second one
is always a refusal. `disk_prompt::unlock` therefore reads what became of what it typed and
types it again when it was refused or not answered, at most as often as the system asks
(three times), and prints a line starting with `repeat:` each time. Typing at
`Starting Cryptography Setup`, before any prompt, loses the passphrase every time; typing at
the prompt lost it once in a run of the `iso` workflow and in none of 34 local boots.

Waiting for the agent makes a new connection for every ping. A connection made before the
guest was ready may never be answered: one opened while the boot kernel was still loading a
hibernation image stayed silent, and a new one was answered at once.

## Check

```
cargo test -p rachi-vmtest          # unit tests, no VM
mise run vmtest                     # the self-check in a VM
```
