//! The idle daemon of the session on the live image (22.1, ADR-0064, ADR-0042
//! p. 4): `rachi-idled` locks after the idle time of the user's `power.toml`,
//! before the machine sleeps and when logind asks, and takes the timeouts of
//! the power source the machine runs on.
//!
//! Nothing decided yet says what enables `rachi-idle.service` for a user, so a
//! scenario starts the unit in the user's session itself. The timeouts are a
//! few seconds, written to the session user's own `power.toml` in the guest.
//!
//! "Locked" is seen as in `lock.rs`, and never by asking `rachi lock`, which
//! would lock by itself: the lock unit runs, the compositor turns a second
//! lock client away, and keys typed on the machine's keyboard do not reach a
//! terminal that was open before. The lock the daemon took is opened with the
//! session user's password each time, so the daemon's own sandbox is known
//! not to reach the checking child.
//!
//! Needs a test image, QEMU and OVMF, so the scenarios are ignored by default;
//! `scripts/vmtest-live.sh` runs them. Nothing of the working copy goes into
//! the guest: the scenarios are about what the image was built with.
//! The sleep of `session_lock_before_sleep` is the kernel's test sleep, see
//! `sleep_and_wake`.

mod common;

use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::{Agent, ShellKind, vmtest};

use common::lockscreen::{
    LIMIT, PASSWORD, SOON, answer, assert_compositor_holds_the_lock, assert_held, lock_process,
    session_with_witness, wait_until, witness_keys,
};
use common::session::{SESSION_USER, Session, in_session, user_manager};
use common::{Scenario, ask, power_off, shell};

const IDLE_UNIT: &str = "rachi-idle.service";
/// No idle time ends in anything.
const NEVER: &str = "[ac]\nlock_s = 0\nscreen_off_s = 0\nsleep_s = 0\n\
                     [battery]\nlock_s = 0\nscreen_off_s = 0\nsleep_s = 0\n";
/// How long a session is watched to say that nothing locked it.
const QUIET: Duration = Duration::from_secs(10);
/// The daemon looks at `power.toml` every two seconds.
const FILE_SEEN: Duration = Duration::from_secs(2);

/// Puts `text` into the session user's `power.toml`.
fn write_power(agent: &mut Agent, text: &str) {
    agent
        .write_file("/tmp/power.toml", text.as_bytes(), 0o644)
        .expect("the settings are written");
    ask(
        agent,
        &format!(
            "home=$(getent passwd {SESSION_USER} | cut -d: -f6) && \
             sudo -u {SESSION_USER} mkdir -p \"$home/.config/rachi\" && \
             install -o {SESSION_USER} -m 644 /tmp/power.toml \"$home/.config/rachi/power.toml.new\" && \
             mv \"$home/.config/rachi/power.toml.new\" \"$home/.config/rachi/power.toml\""
        ),
    );
}

/// The main process of the idle unit, when the unit is active.
fn idle_process(agent: &mut Agent, session: &Session) -> Option<u32> {
    let (_, shown) = user_manager(
        agent,
        session,
        &format!("show --property=ActiveState --property=MainPID {IDLE_UNIT}"),
    );
    let value = |key: &str| {
        shown
            .lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
    };
    let process = value("MainPID")?.parse().ok()?;
    (value("ActiveState") == Some("active") && process != 0).then_some(process)
}

/// Starts the idle unit in the user's session, as whatever enables it one day
/// will, and returns the daemon's process. The replaced component does not run.
fn start_idle(agent: &mut Agent, session: &Session) -> u32 {
    let (code, said) = user_manager(agent, session, &format!("start {IDLE_UNIT}"));
    assert_eq!(code, Some(0), "{IDLE_UNIT} was not started:\n{said}");
    // A daemon that cannot reach the compositor or logind exits at once.
    sleep(Duration::from_secs(2));
    let process = idle_process(agent, session);
    let journal = idle_journal(agent);
    println!("== {IDLE_UNIT} (process {process:?})\n{journal}");
    process.unwrap_or_else(|| panic!("{IDLE_UNIT} does not run:\n{journal}"))
}

/// What the daemon wrote to the journal, with the time since boot.
fn idle_journal(agent: &mut Agent) -> String {
    ask(
        agent,
        &format!(
            "journalctl --boot --no-pager --output=short-monotonic _SYSTEMD_USER_UNIT={IDLE_UNIT}; true"
        ),
    )
}

fn assert_unlocked(agent: &mut Agent, session: &Session, when: &str) {
    assert!(
        lock_process(agent, session).is_none(),
        "{when}: the session was locked"
    );
}

/// Watches the session for `time` without touching its keyboard.
fn stays_unlocked(agent: &mut Agent, session: &Session, time: Duration, when: &str) {
    let started = Instant::now();
    while started.elapsed() < time {
        assert_unlocked(agent, session, when);
        sleep(Duration::from_secs(1));
    }
}

/// Waits until the daemon says in the journal, later than `after` (time since
/// boot), that its lock for `cause` was confirmed. The lock unit alone says
/// less: it is active before the compositor confirmed the lock.
fn wait_locked(agent: &mut Agent, cause: &str, after: f64, limit: Duration) {
    let line = format!("rachi-idled: the lock {cause} locked after");
    wait_until(
        &format!("the daemon locked the session ({cause})"),
        limit,
        || journal_time(agent, &line, after).is_some(),
    );
}

/// Opens the lock with the session user's password: the keyboard is the
/// terminal's again.
fn open_lock(scenario: &mut Scenario, agent: &mut Agent, session: &Session) {
    // The lock's field may still be coming up: a password typed too early is
    // lost, not wrong, so it is typed again until the lock is gone.
    wait_until("the right password ended the lock", LIMIT, || {
        answer(scenario, PASSWORD);
        sleep(Duration::from_secs(4));
        lock_process(agent, session).is_none()
    });
    wait_until("keys reach the terminal after the unlock", SOON, || {
        scenario.vm.type_text("u").expect("keys are typed");
        sleep(Duration::from_secs(1));
        witness_keys(agent).ends_with('u')
    });
}

/// Whether the screens are on, by the kernel's word about every connected
/// output (`dpms` of the connector): the compositor switches them, nobody in
/// the session is asked.
fn screens_on(agent: &mut Agent) -> bool {
    let states = ask(
        agent,
        "for output in /sys/class/drm/card*-*; do \
         [ \"$(cat \"$output/status\")\" = connected ] && cat \"$output/dpms\"; done; true",
    );
    assert!(!states.is_empty(), "the machine has no connected output");
    states.lines().all(|state| state == "On")
}

/// The idle time of `power.toml` locks; typing postpones it; `0` is never; a
/// changed file is taken without a restart; the screens go off later and
/// input brings them back with the session still locked; an idle inhibitor of
/// a client holds all of it off.
#[vmtest(shell = [rachi, none])]
fn session_lock_idle(kind: ShellKind) {
    const LOCK_AFTER: Duration = Duration::from_secs(10);
    const SCREENS_OFF_AFTER: Duration = Duration::from_secs(16);
    let (mut scenario, mut agent, session) =
        session_with_witness(&format!("shell_{kind}_session_lock_idle"), kind);

    let started = uptime(&mut agent);
    // `0` is never: nothing happens to an idle session.
    write_power(&mut agent, NEVER);
    let daemon = start_idle(&mut agent, &session);
    stays_unlocked(&mut agent, &session, QUIET, "with every timeout 0");

    // An idle inhibitor of a client (a video player takes one) holds the lock
    // off for as long as its window is there.
    let inhibitor = start_inhibitor(&mut agent, &session);
    write_power(
        &mut agent,
        &format!(
            "[ac]\nlock_s = {}\nscreen_off_s = {}\n",
            LOCK_AFTER.as_secs(),
            SCREENS_OFF_AFTER.as_secs()
        ),
    );
    stays_unlocked(
        &mut agent,
        &session,
        FILE_SEEN + LOCK_AFTER + Duration::from_secs(5),
        "while a client inhibits idle",
    );
    ask(&mut agent, &format!("kill {inhibitor}"));
    let released = Instant::now();

    // The changed file was taken by the same process. A key typed before the
    // time is up postpones the lock: it comes that long after the key, not
    // after the inhibitor went.
    sleep(Duration::from_secs(6));
    scenario.vm.press(&["shift"]).expect("the key is pressed");
    let typed = Instant::now();
    while released.elapsed() < LOCK_AFTER + Duration::from_secs(3) {
        assert_unlocked(
            &mut agent,
            &session,
            "before the idle time after the last key",
        );
        sleep(Duration::from_millis(500));
    }
    wait_locked(
        &mut agent,
        "on idle",
        started,
        LOCK_AFTER + Duration::from_secs(10),
    );
    assert!(
        typed.elapsed() >= LOCK_AFTER - Duration::from_secs(1),
        "locked {:?} after the last key, the idle time is {LOCK_AFTER:?}",
        typed.elapsed()
    );
    assert_held(&mut scenario, &mut agent, &session, "after the idle time");
    assert_eq!(
        idle_process(&mut agent, &session),
        Some(daemon),
        "the daemon was started again: it did not take the changed file as it ran"
    );

    // Later the screens go off, and a key brings them back; locked all along.
    assert!(screens_on(&mut agent), "the screens were off already");
    wait_until(
        "the screens went off",
        SCREENS_OFF_AFTER + Duration::from_secs(15),
        || !screens_on(&mut agent),
    );
    assert_compositor_holds_the_lock(&mut agent, &session, "with the screens off");
    scenario.vm.press(&["shift"]).expect("the key is pressed");
    wait_until("a key switched the screens on", SOON, || {
        screens_on(&mut agent)
    });
    assert_held(
        &mut scenario,
        &mut agent,
        &session,
        "with the screens on again",
    );

    // The daemon's unit is sandboxed and the lock's must not be: the lock it
    // took is opened by the right password.
    open_lock(&mut scenario, &mut agent, &session);
    println!("== the journal of the daemon\n{}", idle_journal(&mut agent));
    power_off(&mut scenario, agent);
}

/// A window of a client that holds a Wayland idle inhibitor
/// (`zwp_idle_inhibit_manager_v1`), drawn by the Quickshell of the image.
/// Returns its process; the keyboard is the terminal's again once it is gone.
fn start_inhibitor(agent: &mut Agent, session: &Session) -> u32 {
    const CONFIGURATION: &str = "import QtQuick\nimport Quickshell\nimport Quickshell.Wayland\n\
        FloatingWindow {\n    id: window\n    visible: true\n    implicitWidth: 320\n    implicitHeight: 200\n\
        IdleInhibitor {\n        window: window\n        enabled: true\n    }\n}\n";
    ask(
        agent,
        "mkdir -p /tmp/idle-inhibitor && chmod 755 /tmp/idle-inhibitor",
    );
    agent
        .write_file(
            "/tmp/idle-inhibitor/shell.qml",
            CONFIGURATION.as_bytes(),
            0o644,
        )
        .expect("the configuration is written");
    let command = format!(
        "{} setsid quickshell -p /tmp/idle-inhibitor </dev/null >/tmp/idle-inhibitor.log 2>&1 & echo $!",
        session.as_user()
    );
    ask(agent, &command);
    wait_until("the inhibiting window is open", SOON, || {
        in_session(agent, session, "niri msg --json windows", LIMIT)
            .1
            .contains("quickshell")
    });
    ask(agent, "pgrep -n -f 'quickshell -p /tmp/idle-inhibitor$'")
        .parse()
        .expect("the inhibiting client runs")
}

/// The time since boot of the first journal line after `after` that has `text`.
fn journal_time(agent: &mut Agent, text: &str, after: f64) -> Option<f64> {
    let (_, lines) = shell(
        agent,
        &format!("journalctl --boot --no-pager --output=short-monotonic | grep -F -- '{text}'"),
        LIMIT,
    );
    lines
        .lines()
        .filter_map(|line| {
            line.trim_start()
                .strip_prefix('[')?
                .split(']')
                .next()?
                .trim()
                .parse()
                .ok()
        })
        .find(|time: &f64| *time > after)
}

fn uptime(agent: &mut Agent) -> f64 {
    ask(agent, "cut -d ' ' -f 1 /proc/uptime")
        .parse()
        .expect("the uptime is a number")
}

/// Sends the machine to sleep from inside, as a user does, and waits until
/// the guest answers again. The sleep is the kernel's test sleep
/// (`/sys/power/pm_test` = `freezer`): logind, its inhibitors, `PrepareForSleep`
/// and the kernel's own entry into and exit from the sleep are the real ones,
/// but the kernel only freezes the processes and comes back by itself five
/// seconds later. A guest of QEMU with the 3D card did not come back from a
/// full sleep: after a suspend to RAM virtio-gpu fails every command, and
/// after a suspend-to-idle the guest's agent never answered.
fn sleep_and_wake(agent: &mut Agent, back_after: Duration) {
    // In the background: the machine may sleep before the answer is out.
    ask(
        agent,
        "echo freezer > /sys/power/pm_test && \
         setsid sh -c 'sleep 1; systemctl suspend' </dev/null >/dev/null 2>&1 &",
    );
    sleep(back_after);
    let started = Instant::now();
    while agent.ping().is_err() {
        assert!(
            started.elapsed() < LIMIT,
            "the guest did not answer after the wake-up"
        );
        sleep(Duration::from_secs(1));
    }
}

/// `loginctl lock-session` of the user's session: logind's `Lock` signal locks,
/// and the password opens that lock.
#[test]
#[ignore = "needs a test image, QEMU and OVMF: scripts/vmtest-live.sh runs it"]
fn session_lock_logind() {
    let (mut scenario, mut agent, session) =
        session_with_witness("session_lock_logind", ShellKind::None);
    write_power(&mut agent, NEVER);
    let daemon = start_idle(&mut agent, &session);
    let identifier = ask(
        &mut agent,
        &format!("loginctl show-user {SESSION_USER} --property=Display --value"),
    );
    let before = uptime(&mut agent);
    ask(&mut agent, &format!("loginctl lock-session {identifier}"));
    wait_locked(&mut agent, "asked by logind", before, SOON);
    assert_held(
        &mut scenario,
        &mut agent,
        &session,
        "after `loginctl lock-session`",
    );
    open_lock(&mut scenario, &mut agent, &session);
    assert_eq!(idle_process(&mut agent, &session), Some(daemon));
    println!("== the journal of the daemon\n{}", idle_journal(&mut agent));
    power_off(&mut scenario, agent);
}

/// `systemctl suspend` locks before the kernel sleeps, and the session is
/// locked after the wake-up; so does a lock that takes eight seconds, longer
/// than logind waits by itself: the package raises logind's limit to fifteen.
/// A lock slower than that is overtaken by the sleep, which logind and the
/// daemon say in the journal, and the session is locked right after the
/// wake-up.
#[vmtest(shell = [rachi, none])]
fn session_lock_before_sleep(kind: ShellKind) {
    const SLEEP_ENTRY: &str = "PM: suspend entry";
    const SLEEP_EXIT: &str = "PM: suspend exit";
    const OVERTAKEN: &str = "rachi-idled: the machine slept before the lock was confirmed";
    /// What logind says when it stops waiting for a delay inhibitor.
    const GAVE_UP: &str = "but inhibitor timeout is reached";
    let (mut scenario, mut agent, session) =
        session_with_witness(&format!("shell_{kind}_session_lock_before_sleep"), kind);
    // logind runs with the limit of the package's drop-in (15 s), not its own 5 s.
    let limit = ask(
        &mut agent,
        "busctl get-property org.freedesktop.login1 /org/freedesktop/login1 \
         org.freedesktop.login1.Manager InhibitDelayMaxUSec",
    );
    assert_eq!(
        limit, "t 15000000",
        "logind does not wait for a delay inhibitor as long as the package says"
    );
    write_power(&mut agent, NEVER);
    let daemon = start_idle(&mut agent, &session);

    // Sleep: the daemon's line "locked" is in the journal before the kernel's
    // own line about going to sleep, and the session is locked after the wake-up.
    let before = uptime(&mut agent);
    sleep_and_wake(&mut agent, Duration::from_secs(12));
    let journal = idle_journal(&mut agent);
    println!("== the journal of the daemon after the sleep\n{journal}");
    let locked = journal_time(
        &mut agent,
        "rachi-idled: the lock before sleep locked after",
        before,
    )
    .unwrap_or_else(|| panic!("the daemon did not say it locked before sleep:\n{journal}"));
    let entry = journal_time(&mut agent, SLEEP_ENTRY, before).expect("the kernel went to sleep");
    let exit = journal_time(&mut agent, SLEEP_EXIT, before).expect("the kernel woke up");
    println!("locked at {locked}, sleep entry at {entry}, exit at {exit}");
    assert!(
        locked < entry,
        "the kernel went to sleep at {entry}, the lock was confirmed only at {locked}"
    );
    assert_held(&mut scenario, &mut agent, &session, "after the wake-up");
    assert_eq!(idle_process(&mut agent, &session), Some(daemon));
    open_lock(&mut scenario, &mut agent, &session);

    // A lock that takes eight seconds, longer than logind waits by itself
    // (5 s) and shorter than `rachi lock` may take (10 s): with the limit of
    // the package logind waits for it, so the lock is confirmed before the
    // kernel sleeps, and neither logind nor the daemon says it was overtaken.
    ask(
        &mut agent,
        &format!(
            "home=$(getent passwd {SESSION_USER} | cut -d: -f6) && \
             sudo -u {SESSION_USER} mkdir -p \"$home/.config/systemd/user/rachi-lock.service.d\" && \
             printf '[Service]\\nExecStartPre=/usr/bin/sleep 8\\n' | \
             sudo -u {SESSION_USER} tee \"$home/.config/systemd/user/rachi-lock.service.d/slow.conf\" >/dev/null"
        ),
    );
    let (code, said) = user_manager(&mut agent, &session, "daemon-reload");
    assert_eq!(code, Some(0), "the user manager did not reload:\n{said}");
    let before = uptime(&mut agent);
    sleep_and_wake(&mut agent, Duration::from_secs(20));
    wait_locked(&mut agent, "before sleep", before, SOON);
    let journal = idle_journal(&mut agent);
    println!("== the journal of the daemon after the sleep with a slow lock\n{journal}");
    let locked = journal_time(
        &mut agent,
        "rachi-idled: the lock before sleep locked after",
        before,
    )
    .expect("the daemon said it locked");
    wait_until("the kernel went to sleep", SOON, || {
        journal_time(&mut agent, SLEEP_ENTRY, before).is_some()
    });
    let entry = journal_time(&mut agent, SLEEP_ENTRY, before).expect("the kernel went to sleep");
    println!("slow lock: locked at {locked}, sleep entry at {entry}");
    assert!(
        locked - before > 8.0,
        "the lock was not slow: confirmed {} s after the sleep was asked for",
        locked - before
    );
    assert!(
        locked < entry,
        "the kernel went to sleep at {entry}, the slow lock was confirmed only at {locked}"
    );
    assert!(
        journal_time(&mut agent, GAVE_UP, before).is_none(),
        "logind stopped waiting for the slow lock"
    );
    assert!(
        journal_time(&mut agent, OVERTAKEN, before).is_none(),
        "the daemon says the sleep overtook the slow lock:\n{journal}"
    );
    assert_held(
        &mut scenario,
        &mut agent,
        &session,
        "after the wake-up with a slow lock",
    );
    open_lock(&mut scenario, &mut agent, &session);

    // A lock slower than even that limit (the unit takes seventeen seconds to
    // start): the machine sleeps with the session still open. It must not pass
    // without a trace: logind and the daemon both say so, and the lock is taken
    // right after the wake-up.
    ask(
        &mut agent,
        &format!(
            "home=$(getent passwd {SESSION_USER} | cut -d: -f6) && \
             printf '[Service]\\nExecStartPre=/usr/bin/sleep 17\\n' | \
             sudo -u {SESSION_USER} tee \"$home/.config/systemd/user/rachi-lock.service.d/slow.conf\" >/dev/null"
        ),
    );
    let (code, said) = user_manager(&mut agent, &session, "daemon-reload");
    assert_eq!(code, Some(0), "the user manager did not reload:\n{said}");
    let before = uptime(&mut agent);
    sleep_and_wake(&mut agent, Duration::from_secs(24));
    wait_locked(&mut agent, "before sleep", before, SOON);
    let journal = idle_journal(&mut agent);
    println!(
        "== the journal of the daemon after the sleep with a lock that is too slow\n{journal}"
    );
    let entry = journal_time(&mut agent, SLEEP_ENTRY, before).expect("the kernel went to sleep");
    let overtaken = journal_time(&mut agent, OVERTAKEN, before).unwrap_or_else(|| {
        panic!("the daemon did not say the sleep overtook the lock:\n{journal}")
    });
    let locked = journal_time(
        &mut agent,
        "rachi-idled: the lock before sleep locked after",
        before,
    )
    .expect("the daemon said it locked");
    println!("sleep entry at {entry}, the daemon's word at {overtaken}, locked at {locked}");
    assert!(entry < locked, "the lock was not slower than logind waits");
    assert!(
        journal_time(&mut agent, GAVE_UP, before).is_some(),
        "logind did not say it stopped waiting for the inhibitor"
    );
    assert_held(
        &mut scenario,
        &mut agent,
        &session,
        "after the wake-up with a lock that is too slow",
    );
    assert_eq!(idle_process(&mut agent, &session), Some(daemon));
    power_off(&mut scenario, agent);
}

/// `OnBattery` of upower, as the daemon reads it.
fn on_battery(agent: &mut Agent) -> String {
    shell(
        agent,
        "busctl get-property org.freedesktop.UPower /org/freedesktop/UPower \
         org.freedesktop.UPower OnBattery",
        LIMIT,
    )
    .1
}

/// The kernel's test power supply (`test_power`) takes the mains away and
/// gives them back: upower's `OnBattery` follows, and the daemon applies
/// `[battery]` and `[ac]` of `power.toml` as it changes.
#[test]
#[ignore = "needs a test image, QEMU and OVMF: scripts/vmtest-live.sh runs it"]
fn kit_idle_ac_battery() {
    const SUPPLIES: &str = "/sys/module/test_power/parameters";
    const MAINS: &str = "/sys/module/test_power/parameters/ac_online";
    const LOCK_AFTER: Duration = Duration::from_secs(6);
    let (mut scenario, mut agent, session) =
        session_with_witness("kit_idle_ac_battery", ShellKind::None);
    ask(&mut agent, "modprobe test_power");
    wait_until("upower says the machine is on mains", SOON, || {
        on_battery(&mut agent) == "b false"
    });
    write_power(
        &mut agent,
        &format!(
            "[ac]\nlock_s = 0\nscreen_off_s = 0\n[battery]\nlock_s = {}\nscreen_off_s = 0\n",
            LOCK_AFTER.as_secs()
        ),
    );
    let daemon = start_idle(&mut agent, &session);
    stays_unlocked(
        &mut agent,
        &session,
        QUIET,
        "on mains, where the lock is never",
    );

    let switched = uptime(&mut agent);
    // Both of the module's mains supplies go, and the battery says it is drained.
    ask(
        &mut agent,
        &format!(
            "echo off > {MAINS}; echo off > {SUPPLIES}/usb_online; \
             echo discharging > {SUPPLIES}/battery_status"
        ),
    );
    wait_until("upower says the machine is on its battery", SOON, || {
        on_battery(&mut agent) == "b true"
    });
    wait_locked(
        &mut agent,
        "on idle",
        switched,
        LOCK_AFTER + Duration::from_secs(10),
    );
    assert_held(&mut scenario, &mut agent, &session, "on the battery");

    // Back on mains while locked; then opened: nothing locks it again.
    ask(
        &mut agent,
        &format!("echo on > {MAINS}; echo charging > {SUPPLIES}/battery_status"),
    );
    wait_until("upower says the machine is on mains again", SOON, || {
        on_battery(&mut agent) == "b false"
    });
    open_lock(&mut scenario, &mut agent, &session);
    stays_unlocked(&mut agent, &session, QUIET, "on mains again");
    assert_eq!(idle_process(&mut agent, &session), Some(daemon));
    println!("== the journal of the daemon\n{}", idle_journal(&mut agent));
    power_off(&mut scenario, agent);
}
