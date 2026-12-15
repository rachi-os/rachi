//! What the scenarios about the lock screen share (`lock.rs`, `idle.rs`): the
//! lock unit and its processes, the ways to see from outside that the session
//! is locked, the attempt record, passwords typed on the machine's keyboard
//! and the terminal that witnesses the keyboard.

use std::env;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::{Agent, ShellKind};
use serde_json::Value;

use super::session::{
    SESSION_USER, Session, enable_shell, enabled_shells, in_session, user_manager, wait_for_session,
};
use super::{Scenario, ask, live_machine_of, shell};

pub const LIMIT: Duration = Duration::from_secs(60);
pub const SOON: Duration = Duration::from_secs(30);

/// The throw-away password of the session user, and one that is not it. Both
/// are made of keys the key table has.
pub const PASSWORD: &str = "lockpass7";
pub const WRONG_PASSWORD: &str = "wrongpass1";

pub const LOCK_UNIT: &str = "rachi-lock.service";
/// The end of what the unit runs Quickshell with: the place is the package's.
pub const LOCK_CONFIGURATION: &str = "/rachi/lock";
/// The class of the terminal that is open before the lock.
pub const WITNESS: &str = "lock-witness";
/// Where the terminal writes every key it gets, at once.
pub const WITNESS_FILE: &str = "/tmp/lock-witness-keys";
/// PAM holds a wrong answer for 3 s (`pam_faildelay` of the lock's PAM file).
pub const WRONG_ANSWER: Duration = Duration::from_secs(6);
/// The first step of the pause ladder: 3 wrong passwords in a row, 5 minutes.
pub const WRONG_BEFORE_PAUSE: u64 = 3;
pub const FIRST_PAUSE: Duration = Duration::from_secs(300);

pub fn wait_until(what: &str, limit: Duration, mut reached: impl FnMut() -> bool) {
    let started = Instant::now();
    while !reached() {
        assert!(started.elapsed() < limit, "not within {limit:?}: {what}");
        sleep(Duration::from_millis(500));
    }
}

/// The main process of the lock unit, when the unit is active.
pub fn lock_process(agent: &mut Agent, session: &Session) -> Option<u32> {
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
pub fn processes(agent: &mut Agent, name: &str) -> Vec<u32> {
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

pub fn kill(agent: &mut Agent, process: u32) {
    ask(agent, &format!("kill -KILL {process}"));
}

/// Locks the way a user or the idle daemon does: `rachi lock`, which says yes
/// only once the lock process reported the compositor's `locked`.
pub fn lock(agent: &mut Agent, session: &Session) {
    let (code, said) = in_session(agent, session, "rachi lock --json 2>/dev/null", LIMIT);
    println!("== rachi lock (code {code:?})\n{said}");
    assert_eq!(code, Some(0), "`rachi lock` failed:\n{said}");
    let answer: Value = serde_json::from_str(&said)
        .unwrap_or_else(|error| panic!("`rachi lock --json` is no JSON ({error}):\n{said}"));
    assert_eq!(answer["locked"], true, "not locked:\n{said}");
}

/// What the terminal that was open before the lock got from the keyboard.
pub fn witness_keys(agent: &mut Agent) -> String {
    shell(agent, &format!("cat {WITNESS_FILE}"), LIMIT).1
}

/// The compositor's own word: while a client holds the session lock, a second
/// lock client is turned away at once (`ext-session-lock-v1` `finished`).
/// Only asked while our lock must be held, so it never takes the lock itself.
pub fn assert_compositor_holds_the_lock(agent: &mut Agent, session: &Session, when: &str) {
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
pub fn assert_locked(scenario: &mut Scenario, agent: &mut Agent, session: &Session, when: &str) {
    assert!(
        lock_process(agent, session).is_some(),
        "{when}: {LOCK_UNIT} does not run"
    );
    lock(agent, session);
    assert_held(scenario, agent, session, when);
}

/// The same without asking `rachi lock`, which would lock by itself: for a
/// lock that somebody else was to take (the idle daemon).
pub fn assert_held(scenario: &mut Scenario, agent: &mut Agent, session: &Session, when: &str) {
    assert!(
        lock_process(agent, session).is_some(),
        "{when}: {LOCK_UNIT} does not run"
    );
    assert!(
        !processes_of_the_lock(agent).is_empty(),
        "{when}: no Quickshell runs the lock"
    );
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
pub fn processes_of_the_lock(agent: &mut Agent) -> String {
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
pub fn attempts(agent: &mut Agent, session: &Session) -> (u64, Option<u64>) {
    let (_, text) = shell(
        agent,
        &format!("cat {} 2>/dev/null", record_file(session)),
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
pub fn answer(scenario: &mut Scenario, password: &str) {
    scenario.vm.type_text(password).expect("keys are typed");
    scenario.vm.press(&["ret"]).expect("the key is pressed");
}

/// Types wrong passwords until the record has `count` of them. A key typed
/// while the lock process is starting is lost, so the record decides, not the
/// number of tries.
pub fn answer_wrong_until(
    scenario: &mut Scenario,
    agent: &mut Agent,
    session: &Session,
    count: u64,
) {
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
pub fn save_screen(agent: &mut Agent, session: &Session, name: &str) {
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
pub fn open_witness(scenario: &mut Scenario, agent: &mut Agent, session: &Session) {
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
pub fn session_with_witness(name: &str, kind: ShellKind) -> (Scenario, Agent, Session) {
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

/// The time since boot, as the pause is measured (`CLOCK_BOOTTIME`; no sleep
/// in between, so `/proc/uptime` says the same).
pub fn uptime(agent: &mut Agent) -> Duration {
    Duration::from_secs_f64(
        ask(agent, "cut -d ' ' -f 1 /proc/uptime")
            .parse()
            .expect("the uptime is a number"),
    )
}

/// How much of the pause the record names is left.
pub fn pause_left(agent: &mut Agent, session: &Session) -> Option<Duration> {
    let end = Duration::from_millis(attempts(agent, session).1?);
    end.checked_sub(uptime(agent))
        .filter(|left| !left.is_zero())
}

/// The file of the attempt record.
pub fn record_file(session: &Session) -> String {
    format!("{}/rachi/lock-attempts.json", session.runtime_dir)
}

/// Gets a scenario past a pause of minutes without waiting for it: the end of
/// the pause in the record is moved to `left` from now (the count is kept),
/// and the bridge is killed, so that the lock starts one that reads the
/// record. The new bridge then closes the input for `left`, opens it by its
/// own clock when that time is over, and the scenario waits for that.
///
/// This is not a faster clock: the guest's `CLOCK_BOOTTIME` cannot be moved
/// from outside under KVM, and the lock has no switch for tests. So what is
/// run for real is: the end the bridge wrote for each rung (asserted before
/// this is called), a pause read back from the record, its end by the clock
/// after a real wait of seconds, and the count carried over the pause. What is
/// not: that a bridge keeps the input closed for all of the five, fifteen or
/// twenty minutes it wrote; that is the pure ladder's unit tests. It is also
/// what any process of the user can do to lift a pause, see
/// `session_lock_password_isolation`.
pub fn shorten_pause(agent: &mut Agent, session: &Session, left: Duration) {
    let (wrong, paused_until) = attempts(agent, session);
    assert!(paused_until.is_some(), "no pause to shorten");
    let end = (uptime(agent) + left).as_millis();
    let bridges = processes(agent, "rachi-lock-bridge");
    ask(
        agent,
        &format!(
            "printf '{{\"version\":1,\"wrong\":{wrong},\"paused_until_ms\":{end}}}\\n' | \
             sudo -u {SESSION_USER} tee {} >/dev/null",
            record_file(session)
        ),
    );
    for bridge in &bridges {
        kill(agent, *bridge);
    }
    wait_until("the lock started a bridge again", SOON, || {
        let now = processes(agent, "rachi-lock-bridge");
        now.len() == 1 && now != bridges
    });
    assert_eq!(
        attempts(agent, session).0,
        wrong,
        "the new bridge did not keep the count"
    );
    wait_until("the shortened pause is over", SOON, || {
        pause_left(agent, session).is_none()
    });
    // The bridge looks at its clock once a second, then tells the field.
    sleep(Duration::from_secs(2));
}
