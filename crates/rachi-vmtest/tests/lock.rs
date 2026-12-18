//! The lock screen of the session on the live image (22.2, ADR-0042 p. 4): the
//! session stays locked whatever dies, and only the right password opens it.
//!
//! The lock is in the package `rachi` and needs no shell, so `lock_client_crash`
//! runs with `shell.rachi` and in the state without a shell, and so do
//! `lock_attempt_backoff` (the growing pause after wrong passwords) and
//! `session_lock_password_isolation` (what another process of the same user
//! finds to send a password to); `lock_shell_crash` needs a shell to kill.
//! Passwords are typed on the machine's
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
    FIRST_PAUSE, LIMIT, LOCK_UNIT, PASSWORD, SOON, WITNESS, WRONG_ANSWER, WRONG_BEFORE_PAUSE,
    WRONG_PASSWORD, answer, answer_wrong_until, assert_compositor_holds_the_lock, assert_held,
    assert_locked, attempts, kill, lock, lock_process, pause_left, processes,
    processes_of_the_lock, record_file, save_screen, session_with_witness, shorten_pause, uptime,
    wait_until, witness_keys,
};
use common::session::{SESSION_USER, SHELL_UNIT, Session, in_session, user_manager};
use common::{ask, power_off, shell};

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
    let left = Duration::from_millis(paused_until).saturating_sub(uptime(&mut agent));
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

/// The rungs of the pause ladder (22.2): the wrong password in a row that
/// begins a pause, and the pause. Past the third rung every second wrong
/// password begins twenty minutes again; one round of that is run.
const RUNGS: [(u64, Duration); 4] = [
    (3, Duration::from_secs(300)),
    (5, Duration::from_secs(900)),
    (7, Duration::from_secs(1200)),
    (9, Duration::from_secs(1200)),
];

/// Wrong passwords typed on the keyboard climb the whole ladder: each rung
/// begins the pause the specification names, a wrong password between two
/// rungs begins none, the right password opens nothing during a pause, and
/// after the last pause it opens the session and clears the count.
///
/// The pauses are minutes long and the scenario does not wait for them: see
/// [`shorten_pause`] for how it gets past one and for what that leaves
/// unproven. `lock_client_crash` kills the lock during the first pause.
#[vmtest(shell = [rachi, none])]
fn lock_attempt_backoff(kind: ShellKind) {
    let name = format!("shell_{kind}_lock_attempt_backoff");
    let (mut scenario, mut agent, session) = session_with_witness(&name, kind);
    lock(&mut agent, &session);
    let typed_before_the_lock = witness_keys(&mut agent);
    assert_locked(&mut scenario, &mut agent, &session, "after `rachi lock`");

    for (rung, (count, pause)) in RUNGS.into_iter().enumerate() {
        // One short of the rung: counted, and the input stays open.
        answer_wrong_until(&mut scenario, &mut agent, &session, count - 1);
        assert_eq!(
            pause_left(&mut agent, &session),
            None,
            "wrong password {} began a pause",
            count - 1
        );
        answer_wrong_until(&mut scenario, &mut agent, &session, count);
        let left = pause_left(&mut agent, &session)
            .unwrap_or_else(|| panic!("wrong password {count} began no pause"));
        println!("wrong password {count}: the pause has {left:?} left");
        assert!(
            left > pause - Duration::from_secs(60) && left <= pause,
            "wrong password {count}: the pause has {left:?} left, not about {pause:?}"
        );
        if rung == 0 {
            // The right password during the pause: not looked at, nothing changes.
            let record = attempts(&mut agent, &session);
            answer(&mut scenario, PASSWORD);
            sleep(WRONG_ANSWER);
            assert!(
                lock_process(&mut agent, &session).is_some(),
                "the right password opened the session during the pause"
            );
            assert_eq!(
                attempts(&mut agent, &session),
                record,
                "an attempt during the pause changed the record"
            );
        }
        shorten_pause(&mut agent, &session, Duration::from_secs(5));
        assert!(
            lock_process(&mut agent, &session).is_some(),
            "the end of the pause ended the lock"
        );
    }
    assert_compositor_holds_the_lock(&mut agent, &session, "after the last pause");

    // After a pause the right password opens the session and clears the count.
    wait_until("the right password ended the lock", SOON, || {
        answer(&mut scenario, PASSWORD);
        sleep(Duration::from_secs(4));
        lock_process(&mut agent, &session).is_none()
    });
    assert_eq!(
        attempts(&mut agent, &session),
        (0, None),
        "the right password did not clear the count"
    );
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

/// What the open files of a process point at, as root sees them: `<number> <target>` per line.
/// What niri says in JSON to `request` (`niri msg --json <request>`).
fn compositor(agent: &mut Agent, session: &Session, request: &str) -> serde_json::Value {
    let command = format!("niri msg --json {request} 2>/dev/null");
    let (_, said) = in_session(agent, session, &command, LIMIT);
    serde_json::from_str(&said).unwrap_or(serde_json::Value::Null)
}

/// The place of the focused workspace on its output, from 1.
fn focused_workspace(agent: &mut Agent, session: &Session) -> Option<u64> {
    compositor(agent, session, "workspaces")
        .as_array()?
        .iter()
        .find(|workspace| workspace["is_focused"] == true)?["idx"]
        .as_u64()
}

/// The application ids of the windows, sorted.
fn windows(agent: &mut Agent, session: &Session) -> Vec<String> {
    let mut found: Vec<String> = compositor(agent, session, "windows")
        .as_array()
        .into_iter()
        .flatten()
        .map(|window| window["app_id"].as_str().unwrap_or_default().to_owned())
        .collect();
    found.sort();
    found
}

/// The configuration of the session (spec 08.1) as the user unit of `rachi-mod-wm-niri` laid it into the
/// home of the session user before niri started, read by niri itself, and a few of the binds of its generated file
/// pressed on the machine's keyboard: they are the generated file's, not those of niri's own default configuration
/// (which has `Mod+T` for the terminal and no `Mod+Return`, no `Mod+Ctrl+L`). Written once with the
/// shell axis: the binds are the compositor's and need no shell.
#[vmtest(shell = [rachi, none])]
fn session_binds(kind: ShellKind) {
    let name = format!("shell_{kind}_session_binds");
    let (mut scenario, mut agent, session) = session_with_witness(&name, kind);

    let script = format!(
        "home=\"$(getent passwd {SESSION_USER} | cut -d: -f6)\"; \
         cmp \"$home/.config/niri/config.kdl\" /usr/share/rachi/defaults/niri/config.template.kdl \
         && [ \"$(readlink \"$home/.config/rachi/defaults\")\" = /usr/share/rachi/defaults ] \
         && [ -s \"$home/.config/niri/rachi-wm.kdl\" ] \
         && grep -q 'Mod+Return' \"$home/.config/niri/rachi-wm.kdl\" \
         && sudo -u {SESSION_USER} niri validate -c \"$home/.config/niri/config.kdl\" 2>&1"
    );
    let (code, said) = shell(&mut agent, &script, LIMIT);
    println!("== the configuration of the session (code {code:?})\n{said}");
    assert_eq!(
        code,
        Some(0),
        "the home has no configuration of the template, no link to the defaults, no generated binds, or niri refuses it:\n{said}"
    );
    let (_, unit) = user_manager(
        &mut agent,
        &session,
        "show rachi-niri-config.service -p Result -p ExecMainStatus -p ActiveState",
    );
    println!("== the unit that laid it\n{unit}");
    assert!(
        unit.contains("Result=success") && unit.contains("ExecMainStatus=0"),
        "rachi-niri-config.service did not run well:\n{unit}"
    );

    // Mod+2 and Mod+1: the witness terminal is on the first workspace, so there is a second one.
    assert_eq!(focused_workspace(&mut agent, &session), Some(1));
    scenario
        .vm
        .press(&["meta_l", "2"])
        .expect("the keys are pressed");
    wait_until("Mod+2 goes to the second workspace", SOON, || {
        focused_workspace(&mut agent, &session) == Some(2)
    });
    scenario
        .vm
        .press(&["meta_l", "1"])
        .expect("the keys are pressed");
    wait_until("Mod+1 goes back to the first workspace", SOON, || {
        focused_workspace(&mut agent, &session) == Some(1)
    });

    // Mod+Return opens a terminal, Mod+Q closes it: the witness is the only window again.
    let before = windows(&mut agent, &session);
    assert_eq!(before, [WITNESS], "the windows before a terminal is opened");
    scenario
        .vm
        .press(&["meta_l", "ret"])
        .expect("the keys are pressed");
    wait_until("Mod+Return opens a terminal", SOON, || {
        windows(&mut agent, &session).len() == 2
    });
    println!("== the windows: {:?}", windows(&mut agent, &session));
    wait_until("the new terminal has the focus", SOON, || {
        !compositor(&mut agent, &session, "focused-window")["app_id"]
            .as_str()
            .unwrap_or(WITNESS)
            .contains(WITNESS)
    });
    scenario
        .vm
        .press(&["meta_l", "q"])
        .expect("the keys are pressed");
    wait_until("Mod+Q closes the window in focus", SOON, || {
        windows(&mut agent, &session) == before
    });

    // Mod+Ctrl+L locks through `rachi lock`: the lock unit runs, the compositor holds the lock and the
    // keyboard does not reach the terminal.
    assert!(
        lock_process(&mut agent, &session).is_none(),
        "{LOCK_UNIT} runs before the bind"
    );
    scenario
        .vm
        .press(&["meta_l", "ctrl", "l"])
        .expect("the keys are pressed");
    wait_until("Mod+Ctrl+L starts the lock", LIMIT, || {
        lock_process(&mut agent, &session).is_some()
            && !processes_of_the_lock(&mut agent).is_empty()
    });
    lock(&mut agent, &session);
    assert_held(&mut scenario, &mut agent, &session, "after Mod+Ctrl+L");

    power_off(&mut scenario, agent);
}

fn open_files(agent: &mut Agent, process: u32) -> Vec<(String, String)> {
    ask(
        agent,
        &format!(
            "for file in /proc/{process}/fd/*; do echo \"${{file##*/}} $(readlink \"$file\")\"; done"
        ),
    )
    .lines()
    .filter_map(|line| line.split_once(' '))
    .map(|(number, target)| (number.to_owned(), target.to_owned()))
    .collect()
}

/// The processes of the whole machine that hold the anonymous pipe or socket `target` open.
fn holders(agent: &mut Agent, target: &str) -> Vec<u32> {
    let mut found: Vec<u32> = ask(
        agent,
        &format!(
            "for directory in /proc/[0-9]*; do \
                 for file in \"$directory\"/fd/*; do \
                     [ \"$(readlink \"$file\" 2>/dev/null)\" = '{target}' ] && echo \"${{directory#/proc/}}\"; \
                 done; \
             done; true"
        ),
    )
    .lines()
    .filter_map(|line| line.trim().parse().ok())
    .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// Runs a snippet as the session user, the way another program of that user
/// would: its exit code and what it printed.
fn as_the_user(agent: &mut Agent, session: &Session, script: &str) -> (Option<i32>, String) {
    in_session(agent, session, &format!("sh -c '{script}'"), LIMIT)
}

/// While the session is locked, another process of the same user finds
/// nothing with a name to send a password attempt to (22.2, ADR-0042 p. 4):
/// the lock's processes listen on `lock.sock` only, which tells the locked
/// state and refuses everything else; they own no bus name and no FIFO; the
/// bridge reads its attempts from an anonymous pipe that only it and the lock
/// hold, the checking child from an anonymous socket that only it and the
/// bridge hold; the bridge and the child let no other process of the user
/// open their files or memory through `/proc`; a second bridge beside the
/// running one gets nowhere; and neither removing the attempt record nor
/// stopping the unit opens the session or lifts a running pause.
///
/// Not promised and not asserted: that a process of the same user cannot
/// check a password at all, or cannot open the session. It can ask PAM
/// itself, and it can reach the lock's own Quickshell process, which is an
/// ordinary process of the user; the README of `rachi-lock-bridge` says what
/// was seen.
#[vmtest(shell = [rachi, none])]
fn session_lock_password_isolation(kind: ShellKind) {
    let name = format!("shell_{kind}_session_lock_password_isolation");
    let (mut scenario, mut agent, session) = session_with_witness(&name, kind);
    lock(&mut agent, &session);
    assert_locked(&mut scenario, &mut agent, &session, "after `rachi lock`");
    // The bridge starts the checking child with the first attempt.
    answer_wrong_until(&mut scenario, &mut agent, &session, 1);
    let holder = lock_process(&mut agent, &session).expect("the lock unit runs");
    let bridge = processes(&mut agent, "rachi-lock-bridge")[0];
    let child = processes(&mut agent, "rachi-lock-auth")[0];
    println!("the lock is process {holder}, its bridge {bridge}, the checking child {child}");

    // The bridge talks to the lock over two anonymous pipes that nobody else
    // holds, the child to the bridge over an anonymous socket.
    let of_bridge = open_files(&mut agent, bridge);
    let of_child = open_files(&mut agent, child);
    println!("== open files of the bridge\n{of_bridge:?}\n== of the child\n{of_child:?}");
    let target = |files: &[(String, String)], number: &str| {
        files
            .iter()
            .find(|(file, _)| file == number)
            .map(|(_, target)| target.clone())
            .unwrap_or_default()
    };
    for number in ["0", "1"] {
        let pipe = target(&of_bridge, number);
        assert!(
            pipe.starts_with("pipe:["),
            "file {number} of the bridge is no anonymous pipe: {pipe}"
        );
        assert_eq!(
            holders(&mut agent, &pipe),
            {
                let mut both = vec![holder, bridge];
                both.sort_unstable();
                both
            },
            "the pipe {pipe} of the bridge is held by somebody else too"
        );
    }
    let socket = target(&of_child, "0");
    assert!(
        socket.starts_with("socket:["),
        "the child's input is no anonymous socket: {socket}"
    );
    assert_eq!(
        holders(&mut agent, &socket),
        [child],
        "the child's end of the socket is held by somebody else too"
    );

    // Whatever the three processes hold that has a name: `lock.sock`, and what
    // Quickshell makes for itself (its own control socket, which has no
    // function of the lock to call). No FIFO, no bus name.
    let mut named = Vec::new();
    for process in [holder, bridge, child] {
        let inodes: Vec<String> = open_files(&mut agent, process)
            .into_iter()
            .filter_map(|(_, target)| {
                target
                    .strip_prefix("socket:[")
                    .and_then(|rest| rest.strip_suffix(']'))
                    .map(str::to_owned)
            })
            .collect();
        for line in ask(&mut agent, "cat /proc/net/unix").lines().skip(1) {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if let [_, _, _, _, _, _, inode, path] = fields[..]
                && inodes.iter().any(|known| known == inode)
            {
                named.push((process, path.to_owned()));
            }
        }
        let fifos = ask(
            &mut agent,
            &format!(
                "for file in /proc/{process}/fd/*; do target=$(readlink \"$file\"); \
                 case \"$target\" in /*) [ -p \"$target\" ] && echo \"$target\";; esac; done; true"
            ),
        );
        assert!(fifos.is_empty(), "process {process} holds a FIFO: {fifos}");
    }
    named.sort();
    named.dedup();
    println!("== sockets with a name held by the lock's processes\n{named:?}");
    let lock_socket = format!("{}/rachi/lock.sock", session.runtime_dir);
    assert!(
        named.contains(&(bridge, lock_socket.clone())),
        "the bridge does not serve {lock_socket}"
    );
    for (process, path) in &named {
        let known = (*process == bridge && *path == lock_socket)
            || (*process == holder && path.contains("/quickshell/"));
        assert!(
            known,
            "process {process} holds a socket with a name: {path}"
        );
    }
    for bus in ["--user", "--system"] {
        let (_, names) = as_the_user(
            &mut agent,
            &session,
            &format!(
                "DBUS_SESSION_BUS_ADDRESS=unix:path={}/bus busctl {bus} list --no-legend --no-pager",
                session.runtime_dir
            ),
        );
        assert!(
            names.lines().count() > 3,
            "busctl {bus} listed nothing:\n{names}"
        );
        for line in names.lines() {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let owner = fields
                .get(1)
                .and_then(|process| process.parse::<u32>().ok());
            if owner.is_some_and(|owner| [holder, bridge, child].contains(&owner)) {
                assert!(
                    fields[0].starts_with(':'),
                    "a process of the lock owns a bus name ({bus}): {line}"
                );
            }
        }
    }

    // `lock.sock` tells the locked state and refuses everything else.
    let answers = ask_lock_socket(&mut agent, &session, &lock_socket);
    println!("== lock.sock\n{answers:#?}");
    let answer_to = |topic: &str| {
        answers
            .iter()
            .find(|message| message["kind"] == "response" && message["id"] == topic)
            .unwrap_or_else(|| panic!("lock.sock did not answer {topic}: {answers:#?}"))
    };
    assert_eq!(answer_to("lock.state")["data"]["locked"], true);
    for topic in OTHER_TOPICS {
        assert!(
            answer_to(topic)["data"]["error"].is_object(),
            "lock.sock did not refuse {topic}"
        );
    }
    let subscribed = &answer_to("sub")["data"];
    assert!(
        subscribed["state"].get("lock.check").is_none()
            && subscribed["errors"]
                .as_array()
                .is_some_and(|errors| errors.len() == 1),
        "lock.sock let a client subscribe to lock.check: {subscribed}"
    );

    // The bridge and the child are closed to the user's other processes: not
    // their files (a pipe could be opened again and written into), not their
    // memory, where a password passes.
    for (process, file) in [
        (bridge, "fd/0"),
        (bridge, "fd/1"),
        (bridge, "mem"),
        (child, "fd/0"),
        (child, "mem"),
    ] {
        for way in ["<", ">>"] {
            let (code, said) = as_the_user(
                &mut agent,
                &session,
                &format!("exec 3{way}/proc/{process}/{file}"),
            );
            println!("the user opens /proc/{process}/{file} with {way}: code {code:?} {said}");
            assert!(
                code != Some(0) && said.contains("ermission denied"),
                "the user's other processes may open /proc/{process}/{file} ({way}): {said}"
            );
        }
    }

    // A second bridge beside the running one cannot take `lock.sock`, and ours still answers.
    let (code, said) = as_the_user(
        &mut agent,
        &session,
        "timeout 5 rachi-lock-bridge </dev/null",
    );
    println!("== a second bridge (code {code:?})\n{said}");
    assert_eq!(code, Some(1), "a second bridge ran beside ours:\n{said}");
    lock(&mut agent, &session);

    // The user stops the unit: the lock process is gone, the session is not
    // open (the compositor keeps it locked), and `rachi lock` brings the lock back.
    let before = witness_keys(&mut agent);
    let (code, said) = user_manager(&mut agent, &session, &format!("stop {LOCK_UNIT}"));
    assert_eq!(code, Some(0), "the unit was not stopped:\n{said}");
    assert!(lock_process(&mut agent, &session).is_none());
    scenario.vm.type_text("zz").expect("keys are typed");
    sleep(Duration::from_secs(1));
    assert_eq!(
        witness_keys(&mut agent),
        before,
        "stopping the unit opened the session: keys reached a window"
    );
    lock(&mut agent, &session);
    assert_locked(
        &mut scenario,
        &mut agent,
        &session,
        "after the unit was stopped and the session locked again",
    );

    // The limit holds: wrong passwords up to the pause, then the record is
    // removed and a clean one put in its place by the user. The bridge that
    // runs keeps the pause, and the right password opens nothing.
    answer_wrong_until(&mut scenario, &mut agent, &session, WRONG_BEFORE_PAUSE);
    assert!(pause_left(&mut agent, &session).is_some());
    let record = record_file(&session);
    for change in [
        format!("rm {record}"),
        format!("printf \"%s\\n\" \"{{\\\"version\\\":1,\\\"wrong\\\":0}}\" > {record}"),
    ] {
        let (code, said) = as_the_user(&mut agent, &session, &change);
        assert_eq!(code, Some(0), "`{change}` failed: {said}");
        answer(&mut scenario, PASSWORD);
        sleep(WRONG_ANSWER);
        assert!(
            lock_process(&mut agent, &session).is_some(),
            "after `{change}` the right password opened the session during the pause"
        );
    }
    assert_compositor_holds_the_lock(&mut agent, &session, "after the record was changed");
    assert_eq!(
        witness_keys(&mut agent),
        before,
        "keys reached a window behind the lock"
    );
    power_off(&mut scenario, agent);
}

/// What a client may not ask of `lock.sock`.
const OTHER_TOPICS: [&str; 3] = ["lock.check", "lock.unlock", "lock.event"];

/// Asks `lock.sock` for the state and for things it does not do, with the
/// Quickshell of the image as the client (the image has no other program
/// that talks to a socket), and returns every message that came back.
fn ask_lock_socket(agent: &mut Agent, session: &Session, socket: &str) -> Vec<serde_json::Value> {
    const MARK: &str = "lock-socket-said ";
    let requests: Vec<String> = ["lock.state"]
        .into_iter()
        .chain(OTHER_TOPICS)
        .map(|topic| {
            format!(
                r#"{{"v":1,"id":"{topic}","kind":"request","topic":"{topic}","data":{{"password":"{PASSWORD}"}}}}"#
            )
        })
        .chain([
            r#"{"v":1,"id":"sub","kind":"request","topic":"sub","data":{"topics":["lock.check"]}}"#
                .to_owned(),
        ])
        .collect();
    // The requests go out once the socket has greeted the client.
    let configuration = format!(
        "import QtQml\nimport Quickshell\nimport Quickshell.Io\n\
         ShellRoot {{\n    Socket {{\n        id: socket\n        path: \"{socket}\"\n        connected: true\n\
         parser: SplitParser {{\n            onRead: line => {{\n                console.log(\"{MARK}\" + line)\n\
         if (line.includes(\"hello\")) {{\n                    socket.write({lines} + \"\\n\")\n\
         socket.flush()\n                }}\n            }}\n        }}\n    }}\n}}\n",
        lines = serde_json::Value::from(requests.join("\n"))
    );
    ask(
        agent,
        "mkdir -p /tmp/lock-socket && chmod 755 /tmp/lock-socket",
    );
    agent
        .write_file(
            "/tmp/lock-socket/shell.qml",
            configuration.as_bytes(),
            0o644,
        )
        .expect("the configuration is written");
    let (_, said) = in_session(
        agent,
        session,
        "timeout --signal=KILL 6 quickshell -p /tmp/lock-socket",
        LIMIT,
    );
    let messages: Vec<serde_json::Value> = said
        .lines()
        .filter_map(|line| line.split_once(MARK))
        .filter_map(|(_, message)| serde_json::from_str(message).ok())
        .collect();
    assert!(
        messages.iter().any(|message| message["topic"] == "hello"),
        "lock.sock did not greet the client:\n{said}"
    );
    messages
}
