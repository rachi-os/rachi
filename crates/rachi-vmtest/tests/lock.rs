//! The lock screen of the session on the live image (22.2, ADR-0042 p. 4): the
//! session stays locked whatever dies, and only the right password opens it.
//!
//! The lock is in the package `rachi` and needs no shell, so `lock_client_crash`
//! runs with `shell.rachi` and in the state without a shell; `lock_shell_crash`
//! needs a shell to kill. Passwords are typed on the machine's
//! keyboard, so they go through the lock surface, the bridge, the checking
//! child and the real PAM stack of `/etc/pam.d/rachi-lock`. The session user
//! gets a throw-away password inside the guest first.
//!
//! What says "locked" is not only our own answer: keys typed on the machine's
//! keyboard do not reach a terminal that was open before the lock, and the
//! compositor refuses a second lock client while ours holds the lock. There is
//! no picture of the locked screen: niri takes none while locked and QEMU
//! cannot dump a 3D card.
//!
//! Needs a test image, QEMU and OVMF, so the scenarios are ignored by default;
//! `scripts/vmtest-live.sh` runs them. Nothing of the working copy goes into
//! the guest: the scenarios are about what the image was built with.

mod common;

use std::env;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::{Agent, ShellKind, vmtest};
use serde_json::Value;

use common::session::{
    SESSION_USER, SHELL_UNIT, Session, enable_shell, enabled_shells, in_session, user_manager,
    wait_for_session,
};
use common::{Scenario, ask, live_machine_of, power_off, shell};

const LIMIT: Duration = Duration::from_secs(60);
const SOON: Duration = Duration::from_secs(30);

/// The throw-away password of the session user, and one that is not it. Both
/// are made of keys the key table has.
const PASSWORD: &str = "lockpass7";
const WRONG_PASSWORD: &str = "wrongpass1";

const LOCK_UNIT: &str = "rachi-lock.service";
/// The end of what the unit runs Quickshell with: the place is the package's.
const LOCK_CONFIGURATION: &str = "/rachi/lock";
/// The class of the terminal that is open before the lock.
const WITNESS: &str = "lock-witness";
/// Where the terminal writes every key it gets, at once.
const WITNESS_FILE: &str = "/tmp/lock-witness-keys";
/// PAM holds a wrong answer for 3 s (`pam_faildelay` of the lock's PAM file).
const WRONG_ANSWER: Duration = Duration::from_secs(6);
/// The first step of the pause ladder: 3 wrong passwords in a row, 5 minutes.
const WRONG_BEFORE_PAUSE: u64 = 3;
const FIRST_PAUSE: Duration = Duration::from_secs(300);

fn wait_until(what: &str, limit: Duration, mut reached: impl FnMut() -> bool) {
    let started = Instant::now();
    while !reached() {
        assert!(started.elapsed() < limit, "not within {limit:?}: {what}");
        sleep(Duration::from_millis(500));
    }
}

/// The main process of the lock unit, when the unit is active.
fn lock_process(agent: &mut Agent, session: &Session) -> Option<u32> {
    let (_, shown) = user_manager(
        agent,
        session,
        &format!("show --property=ActiveState --property=MainPID {LOCK_UNIT}"),
    );
    let value = |key: &str| {
        shown
            .lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
    };
    let process = value("MainPID")?.parse().ok()?;
    (value("ActiveState") == Some("active") && process != 0).then_some(process)
}

/// The processes of the session user that run the program `name`, whatever
/// directory it was started from.
fn processes(agent: &mut Agent, name: &str) -> Vec<u32> {
    shell(
        agent,
        &format!("pgrep -u {SESSION_USER} -f '(^|/){name}$'"),
        LIMIT,
    )
    .1
    .lines()
    .filter_map(|line| line.trim().parse().ok())
    .collect()
}

fn kill(agent: &mut Agent, process: u32) {
    ask(agent, &format!("kill -KILL {process}"));
}

/// Locks the way a user or the idle daemon does: `rachi lock`, which says yes
/// only once the lock process reported the compositor's `locked`.
fn lock(agent: &mut Agent, session: &Session) {
    let (code, said) = in_session(agent, session, "rachi lock --json 2>/dev/null", LIMIT);
    println!("== rachi lock (code {code:?})\n{said}");
    assert_eq!(code, Some(0), "`rachi lock` failed:\n{said}");
    let answer: Value = serde_json::from_str(&said)
        .unwrap_or_else(|error| panic!("`rachi lock --json` is no JSON ({error}):\n{said}"));
    assert_eq!(answer["locked"], true, "not locked:\n{said}");
}

/// What the terminal that was open before the lock got from the keyboard.
fn witness_keys(agent: &mut Agent) -> String {
    shell(agent, &format!("cat {WITNESS_FILE}"), LIMIT).1
}

/// The compositor's own word: while a client holds the session lock, a second
/// lock client is turned away at once (`ext-session-lock-v1` `finished`).
/// Only asked while our lock must be held, so it never takes the lock itself.
fn assert_compositor_holds_the_lock(agent: &mut Agent, session: &Session, when: &str) {
    let (code, said) = in_session(
        agent,
        session,
        "timeout --signal=KILL 5 swaylock --color 000000",
        LIMIT,
    );
    println!("== a second lock client {when} (code {code:?})\n{said}");
    assert!(
        code.is_some_and(|code| code != 0 && code != 137),
        "{when}: the compositor let a second client lock, so nobody held the lock (code {code:?}):\n{said}"
    );
}

/// Locked, as far as it can be seen from outside the lock: the unit runs
/// Quickshell on the lock's configuration, the lock process says `locked`, the
/// compositor turns a second lock client away, and the keyboard does not reach
/// the terminal, which has what it had before.
fn assert_locked(scenario: &mut Scenario, agent: &mut Agent, session: &Session, when: &str) {
    let process = lock_process(agent, session);
    assert!(process.is_some(), "{when}: {LOCK_UNIT} does not run");
    assert!(
        !processes_of_the_lock(agent).is_empty(),
        "{when}: no Quickshell runs the lock"
    );
    lock(agent, session);
    assert_compositor_holds_the_lock(agent, session, when);
    let before = witness_keys(agent);
    // Typed and taken back, so the lock's field is empty again and no attempt is made.
    scenario.vm.type_text("zz").expect("keys are typed");
    for _ in 0..2 {
        scenario
            .vm
            .press(&["backspace"])
            .expect("the key is pressed");
    }
    sleep(Duration::from_secs(1));
    assert_eq!(
        witness_keys(agent),
        before,
        "{when}: keys reached a window behind the lock"
    );
}

/// The Quickshell processes that run the lock's configuration, one per line.
fn processes_of_the_lock(agent: &mut Agent) -> String {
    shell(
        agent,
        &format!("pgrep -a -u {SESSION_USER} -x quickshell"),
        LIMIT,
    )
    .1
    .lines()
    .filter(|line| line.ends_with(LOCK_CONFIGURATION))
    .collect::<Vec<_>>()
    .join("\n")
}

/// The attempt record of the bridge: wrong passwords in a row, and the end of
/// the pause in milliseconds since boot when one runs. No record is no count.
fn attempts(agent: &mut Agent, session: &Session) -> (u64, Option<u64>) {
    let (_, text) = shell(
        agent,
        &format!(
            "cat {}/rachi/lock-attempts.json 2>/dev/null",
            session.runtime_dir
        ),
        LIMIT,
    );
    if text.is_empty() {
        return (0, None);
    }
    let record: Value = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("the attempt record is no JSON ({error}):\n{text}"));
    (
        record["wrong"].as_u64().expect("the record has a count"),
        record["paused_until_ms"].as_u64(),
    )
}

/// Types a password into the lock and presses Enter.
fn answer(scenario: &mut Scenario, password: &str) {
    scenario.vm.type_text(password).expect("keys are typed");
    scenario.vm.press(&["ret"]).expect("the key is pressed");
}

/// Types wrong passwords until the record has `count` of them. A key typed
/// while the lock process is starting is lost, so the record decides, not the
/// number of tries.
fn answer_wrong_until(scenario: &mut Scenario, agent: &mut Agent, session: &Session, count: u64) {
    let started = Instant::now();
    while attempts(agent, session).0 < count {
        assert!(
            started.elapsed() < Duration::from_secs(90),
            "wrong passwords were not counted up to {count}: {:?}",
            attempts(agent, session)
        );
        answer(scenario, WRONG_PASSWORD);
        sleep(WRONG_ANSWER);
    }
    assert_eq!(
        attempts(agent, session).0,
        count,
        "more wrong passwords were counted than typed"
    );
}

/// Takes the picture with the compositor and saves it as evidence. Only of an
/// unlocked session: niri refuses its screenshot action while the session is
/// locked, and QEMU cannot dump a 3D card, so there is no picture of the lock
/// surface itself.
fn save_screen(agent: &mut Agent, session: &Session, name: &str) {
    let guest_file = format!("/tmp/{name}.png");
    let (_, taken) = in_session(
        agent,
        session,
        &format!("niri msg action screenshot-screen --path {guest_file}"),
        LIMIT,
    );
    wait_until("the compositor wrote the screenshot", SOON, || {
        ask(agent, &format!("test -s {guest_file} && echo ready; true")) == "ready"
    });
    let picture = agent
        .read_file(&guest_file)
        .unwrap_or_else(|error| panic!("the screenshot is read ({error:?}): {taken}"));
    let file = env::var_os("VMTEST_SCREENSHOT_DIR")
        .map_or_else(env::temp_dir, PathBuf::from)
        .join(format!("{name}.png"));
    std::fs::write(&file, &picture).expect("the screenshot is saved");
    println!("screenshot: {} ({} bytes)", file.display(), picture.len());
}

/// Opens the terminal that witnesses the keyboard and checks that it does:
/// what is typed before the lock arrives in its file.
fn open_witness(scenario: &mut Scenario, agent: &mut Agent, session: &Session) {
    let command = format!(
        "{} setsid alacritty --class {WITNESS} --title {WITNESS} -e sh -c \
         'stty -icanon -echo; exec cat > {WITNESS_FILE}' </dev/null >/dev/null 2>&1 &",
        session.as_user()
    );
    ask(agent, &command);
    wait_until("the terminal is the focused window", SOON, || {
        in_session(agent, session, "niri msg --json focused-window", LIMIT)
            .1
            .contains(WITNESS)
    });
    wait_until("keys reach the terminal before the lock", SOON, || {
        scenario.vm.type_text("a").expect("keys are typed");
        sleep(Duration::from_secs(1));
        !witness_keys(agent).is_empty()
    });
}

/// A machine in the session of the live image, with the shell of `kind`, a
/// password for the session user and the witness terminal open.
fn session_with_witness(name: &str, kind: ShellKind) -> (Scenario, Agent, Session) {
    let (mut scenario, mut agent) = live_machine_of(name, |spec| {
        // The compositor needs a 3D card to draw on; the disk is not used.
        spec.accelerated_3d = true;
        spec.disk_gb = 1;
    });
    let session = wait_for_session(&mut agent);
    if let Some(module) = kind.module() {
        enable_shell(&mut agent, &session, module);
    }
    let expected: Vec<String> = kind.module().into_iter().map(str::to_owned).collect();
    assert_eq!(
        enabled_shells(&mut agent),
        expected,
        "the enabled shells are not those of shell = {kind}"
    );
    ask(
        &mut agent,
        &format!("echo '{SESSION_USER}:{PASSWORD}' | chpasswd"),
    );
    open_witness(&mut scenario, &mut agent, &session);
    (scenario, agent, session)
}

#[vmtest(shell = [rachi, none])]
fn lock_client_crash(kind: ShellKind) {
    let name = format!("shell_{kind}_lock_client_crash");
    let (mut scenario, mut agent, session) = session_with_witness(&name, kind);
    save_screen(&mut agent, &session, &format!("{name}_before"));

    // Locked: `rachi lock` says so, and so do the compositor and the keyboard.
    lock(&mut agent, &session);
    let first = lock_process(&mut agent, &session).expect("the lock unit runs");
    let typed_before_the_lock = witness_keys(&mut agent);
    assert_locked(&mut scenario, &mut agent, &session, "after `rachi lock`");

    // The lock process is killed: keys typed at once go nowhere, the unit
    // starts it again and it holds the lock again.
    kill(&mut agent, first);
    scenario.vm.type_text("kk").expect("keys are typed");
    for _ in 0..2 {
        scenario
            .vm
            .press(&["backspace"])
            .expect("the key is pressed");
    }
    wait_until("the unit started the lock again", SOON, || {
        lock_process(&mut agent, &session).is_some_and(|process| process != first)
    });
    assert_locked(
        &mut scenario,
        &mut agent,
        &session,
        "after the lock was killed",
    );

    // A wrong password is counted and opens nothing.
    let counted = attempts(&mut agent, &session).0;
    assert_eq!(counted, 0, "attempts were counted before any password");
    answer_wrong_until(&mut scenario, &mut agent, &session, counted + 1);
    assert!(
        lock_process(&mut agent, &session).is_some(),
        "a wrong password ended the lock"
    );

    // The checking child is killed while it checks: a failed attempt, counted.
    answer(&mut scenario, WRONG_PASSWORD);
    wait_until("the checking child holds the wrong answer", SOON, || {
        !processes(&mut agent, "rachi-lock-auth").is_empty()
            && attempts(&mut agent, &session).0 == counted + 2
    });
    for child in processes(&mut agent, "rachi-lock-auth") {
        kill(&mut agent, child);
    }
    sleep(WRONG_ANSWER);
    assert_eq!(attempts(&mut agent, &session), (counted + 2, None));
    assert!(
        lock_process(&mut agent, &session).is_some(),
        "the death of the checking child ended the lock"
    );

    // Only the bridge is killed: the lock starts it again, the count is kept,
    // nothing opens, and the field has somebody to answer: the right password
    // opens the session.
    let bridges = processes(&mut agent, "rachi-lock-bridge");
    assert_eq!(bridges.len(), 1, "one bridge runs: {bridges:?}");
    kill(&mut agent, bridges[0]);
    wait_until("the lock started a bridge again", SOON, || {
        let now = processes(&mut agent, "rachi-lock-bridge");
        now.len() == 1 && now != bridges
    });
    assert_eq!(attempts(&mut agent, &session), (counted + 2, None));
    let holder = lock_process(&mut agent, &session);
    assert!(holder.is_some(), "the death of the bridge ended the lock");
    lock(&mut agent, &session);
    assert_compositor_holds_the_lock(&mut agent, &session, "after the bridge was killed");

    answer(&mut scenario, PASSWORD);
    wait_until("the right password ended the lock", SOON, || {
        lock_process(&mut agent, &session).is_none()
    });
    assert_eq!(
        attempts(&mut agent, &session),
        (0, None),
        "the right password did not clear the count"
    );
    // The keyboard is the terminal's again, and nothing typed while locked
    // (the passwords among it) ever reached it.
    wait_until("keys reach the terminal after the unlock", SOON, || {
        scenario.vm.type_text("u").expect("keys are typed");
        sleep(Duration::from_secs(1));
        witness_keys(&mut agent).ends_with('u')
    });
    let typed = witness_keys(&mut agent);
    let after = typed.strip_prefix(typed_before_the_lock.as_str());
    assert!(
        after.is_some_and(|after| !after.is_empty() && after.chars().all(|key| key == 'u')),
        "the terminal got keys typed while the session was locked: {typed:?}"
    );
    assert!(
        processes_of_the_lock(&mut agent).is_empty(),
        "the lock process stayed after the unlock"
    );
    save_screen(&mut agent, &session, &format!("{name}_unlocked"));

    // Locked again, and wrong passwords up to the pause. The lock is killed
    // during the pause: after the restart the pause is the same, and the right
    // password does not open the session while it runs.
    lock(&mut agent, &session);
    answer_wrong_until(&mut scenario, &mut agent, &session, WRONG_BEFORE_PAUSE);
    let (wrong, paused_until) = attempts(&mut agent, &session);
    let paused_until = paused_until.expect("the third wrong password began a pause");
    let uptime = Duration::from_secs_f64(
        ask(&mut agent, "cut -d ' ' -f 1 /proc/uptime")
            .parse()
            .expect("the uptime is a number"),
    );
    let left = Duration::from_millis(paused_until).saturating_sub(uptime);
    assert!(
        left > FIRST_PAUSE - Duration::from_secs(60) && left <= FIRST_PAUSE,
        "the pause has {left:?} left, not about {FIRST_PAUSE:?}"
    );
    let paused = lock_process(&mut agent, &session).expect("the lock unit runs");
    kill(&mut agent, paused);
    wait_until("the unit started the lock again", SOON, || {
        lock_process(&mut agent, &session).is_some_and(|process| process != paused)
    });
    lock(&mut agent, &session);
    assert_eq!(
        attempts(&mut agent, &session),
        (wrong, Some(paused_until)),
        "the restart changed the pause"
    );
    answer(&mut scenario, PASSWORD);
    sleep(WRONG_ANSWER);
    assert!(
        lock_process(&mut agent, &session).is_some(),
        "the right password opened the session during the pause"
    );
    assert_eq!(
        attempts(&mut agent, &session),
        (wrong, Some(paused_until)),
        "an attempt during the pause changed it"
    );
    assert_compositor_holds_the_lock(&mut agent, &session, "during the pause, after a restart");

    power_off(&mut scenario, agent);
}

/// The shell is killed while the session is locked: the lock is a process of
/// its own, so nothing about it changes, and the right password still opens
/// the session.
#[vmtest(shell = [rachi])]
fn lock_shell_crash(kind: ShellKind) {
    let name = format!("shell_{kind}_lock_shell_crash");
    let (mut scenario, mut agent, session) = session_with_witness(&name, kind);
    let shell_process = |agent: &mut Agent| -> Option<u32> {
        let (_, shown) = user_manager(
            agent,
            &session,
            &format!("show --property=MainPID --value {SHELL_UNIT}"),
        );
        shown.parse().ok().filter(|process| *process != 0)
    };

    lock(&mut agent, &session);
    let holder = lock_process(&mut agent, &session).expect("the lock unit runs");
    let typed_before_the_lock = witness_keys(&mut agent);
    assert_locked(&mut scenario, &mut agent, &session, "after `rachi lock`");

    let first = shell_process(&mut agent).expect("the shell unit runs");
    kill(&mut agent, first);
    scenario.vm.type_text("kk").expect("keys are typed");
    for _ in 0..2 {
        scenario
            .vm
            .press(&["backspace"])
            .expect("the key is pressed");
    }
    assert_locked(
        &mut scenario,
        &mut agent,
        &session,
        "after the shell was killed",
    );
    assert_eq!(
        lock_process(&mut agent, &session),
        Some(holder),
        "the lock process is another one after the shell was killed"
    );
    // The unit brings the shell back behind the lock, which stays.
    wait_until("the unit started the shell again", SOON, || {
        shell_process(&mut agent).is_some_and(|process| process != first)
    });
    assert_locked(
        &mut scenario,
        &mut agent,
        &session,
        "after the shell came back",
    );
    assert_eq!(attempts(&mut agent, &session), (0, None));

    answer(&mut scenario, PASSWORD);
    wait_until("the right password ended the lock", SOON, || {
        lock_process(&mut agent, &session).is_none()
    });
    wait_until("keys reach the terminal after the unlock", SOON, || {
        scenario.vm.type_text("u").expect("keys are typed");
        sleep(Duration::from_secs(1));
        witness_keys(&mut agent).ends_with('u')
    });
    let typed = witness_keys(&mut agent);
    let after = typed.strip_prefix(typed_before_the_lock.as_str());
    assert!(
        after.is_some_and(|after| !after.is_empty() && after.chars().all(|key| key == 'u')),
        "the terminal got keys typed while the session was locked: {typed:?}"
    );
    power_off(&mut scenario, agent);
}
