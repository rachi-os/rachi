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

use std::thread::sleep;
use std::time::Duration;

use rachi_vmtest::{Agent, ShellKind, vmtest};

use common::lockscreen::{
    FIRST_PAUSE, PASSWORD, SOON, WRONG_ANSWER, WRONG_BEFORE_PAUSE, WRONG_PASSWORD, answer,
    answer_wrong_until, assert_compositor_holds_the_lock, assert_locked, attempts, kill, lock,
    lock_process, processes, processes_of_the_lock, save_screen, session_with_witness, wait_until,
    witness_keys,
};
use common::session::{SHELL_UNIT, user_manager};
use common::{ask, power_off};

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
