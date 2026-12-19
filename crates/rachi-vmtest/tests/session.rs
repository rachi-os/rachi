//! The three facts of systemd that ADR-0069 stands on, proved on the live
//! image before any unit of ours moves (M9 T94a): our units of the session
//! live in `rachi-session.target`, which only the session of our compositor
//! pulls in, and a unit of another desktop is held off in our session by a
//! condition on `RACHI_SESSION`.
//!
//! 1. A target masked for the user (`~/.config/systemd/user/<target>` ->
//!    `/dev/null`) pulls in none of its `.wants/`.
//! 2. `ConditionEnvironment=` sees a variable set by `systemctl --user
//!    set-environment` in a unit it is ordered after (`After=`).
//! 3. In a session that does not pull the target, no unit of ours starts.
//!
//! The units are laid by hand under `/etc/systemd/user` (T94b ships the real
//! target and the unit of the variable; the scenario then uses those).
//!
//! What upstream `niri-session` does around them (read from
//! `resources/niri-session` and `resources/niri.service` of niri, tag v26.04
//! and `main`): it imports the whole login environment into the user manager
//! (`dbus-update-activation-environment --systemd --all` on `main`,
//! `systemctl --user import-environment` before), runs `systemctl --user
//! --wait start niri.service`, then starts `niri-shutdown.target` (which
//! conflicts with `graphical-session.target`) and unsets only
//! `WAYLAND_DISPLAY DISPLAY XDG_SESSION_TYPE XDG_CURRENT_DESKTOP NIRI_SOCKET`.
//! It never unsets `RACHI_SESSION`: the unit that sets it must unset it when
//! it stops. `niri.service` has `BindsTo=` and `Before=graphical-session.target`,
//! so one start of it pulls `graphical-session.target` and everything in
//! `niri.service.wants/` into the same transaction.
//!
//! Needs a test image, QEMU and OVMF, so the scenario is ignored by default;
//! `scripts/vmtest-live.sh` runs it.

mod common;

use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_vmtest::Agent;

use common::session::{SESSION_USER, Session, in_session, user_manager, wait_for_session};
use common::{live_machine_of, power_off, shell};

const LIMIT: Duration = Duration::from_secs(60);
/// How long a session may take to end, and a new one to have a compositor.
const SESSION_TURN: Duration = Duration::from_secs(90);

const TARGET: &str = "rachi-session.target";
const ENVIRONMENT_UNIT: &str = "rachi-session-env.service";
/// A unit of ours: wanted by the target only.
const PROBE: &str = "rachi-session-probe.service";
/// A unit of another desktop: wanted by `graphical-session.target`, held off
/// by the drop-in of spec 02.6.
const RIVAL: &str = "session-rival.service";
const UNITS: [&str; 4] = [TARGET, ENVIRONMENT_UNIT, PROBE, RIVAL];
const MARK: &str = "RACHI_SESSION=1";

/// The system-wide user units, below the root of the guest.
const SYSTEM_UNITS: &str = "etc/systemd/user";
/// The link the package of the wm module will lay (T94b), in [`SYSTEM_UNITS`].
const COMPOSITOR_LINK: &str = "niri.service.wants/rachi-session.target";

const TARGET_FILE: &str = "\
[Unit]
Description=The session of RachiOS (laid by session_units_stay_in_our_session)
BindsTo=graphical-session.target
After=graphical-session.target
";

const ENVIRONMENT_FILE: &str = "\
[Unit]
Description=RACHI_SESSION in the user manager while rachi-session.target is active
PartOf=rachi-session.target
Before=graphical-session.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/bin/systemctl --user set-environment RACHI_SESSION=1
ExecStop=/usr/bin/systemctl --user unset-environment RACHI_SESSION

[Install]
WantedBy=rachi-session.target
";

const PROBE_FILE: &str = "\
[Unit]
Description=A unit of ours in the session (laid by session_units_stay_in_our_session)
PartOf=rachi-session.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/bin/true

[Install]
WantedBy=rachi-session.target
";

const RIVAL_FILE: &str = "\
[Unit]
Description=A unit of another desktop (laid by session_units_stay_in_our_session)
PartOf=graphical-session.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/bin/true

[Install]
WantedBy=graphical-session.target
";

/// The drop-in `adopt` writes for a rival, as spec 02.6 gives it.
const HOLD_OFF_FILE: &str = "\
[Unit]
After=rachi-session-env.service
ConditionEnvironment=!RACHI_SESSION
";

/// What the user manager says of one unit.
struct UnitState {
    load: String,
    active: String,
    result: String,
    condition: String,
}

fn unit_state(agent: &mut Agent, session: &Session, unit: &str) -> UnitState {
    let (_, shown) = user_manager(
        agent,
        session,
        &format!("show -p LoadState,ActiveState,Result,ConditionResult {unit}"),
    );
    let value = |name: &str| {
        shown
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{name}=")))
            .unwrap_or_default()
            .to_owned()
    };
    UnitState {
        load: value("LoadState"),
        active: value("ActiveState"),
        result: value("Result"),
        condition: value("ConditionResult"),
    }
}

/// Everything a failed assertion needs: the units, the manager's
/// environment and what the manager logged about them.
fn evidence(agent: &mut Agent, session: &Session) -> String {
    let (_, units) = user_manager(
        agent,
        session,
        &format!(
            "show -p Id,LoadState,ActiveState,SubState,Result,ConditionResult,FragmentPath,DropInPaths {}",
            UNITS.join(" ")
        ),
    );
    let (_, environment) = user_manager(agent, session, "show-environment");
    let (_, journal) = shell(
        agent,
        &format!(
            "journalctl -b -q --no-pager _UID=$(id -u {SESSION_USER}) \
             | grep -E 'rachi-session|session-rival' | tail -n 40"
        ),
        LIMIT,
    );
    format!(
        "== systemctl --user show\n{units}\n== systemctl --user show-environment\n{environment}\n\
         == the manager's journal about the units\n{journal}"
    )
}

fn has_mark(agent: &mut Agent, session: &Session) -> bool {
    let (_, environment) = user_manager(agent, session, "show-environment");
    environment.lines().any(|line| line == MARK)
}

/// Waits until the session reached `graphical-session.target` and the user
/// manager has no job left: every unit of the session had its turn.
fn wait_until_settled(agent: &mut Agent, session: &Session) {
    let started = Instant::now();
    loop {
        let (_, reached) = user_manager(agent, session, "is-active graphical-session.target");
        let (_, jobs) = user_manager(agent, session, "list-jobs --no-legend");
        if reached == "active" && jobs.is_empty() {
            return;
        }
        if started.elapsed() > LIMIT {
            let found = evidence(agent, session);
            panic!(
                "the session did not settle within {LIMIT:?}: graphical-session.target is \
                 {reached}, jobs:\n{jobs}\n{found}"
            );
        }
        sleep(Duration::from_secs(1));
    }
}

/// Waits until `pattern` matches a process of the session user, or no longer does.
fn wait_for_processes(agent: &mut Agent, pattern: &str, present: bool, what: &str) {
    let started = Instant::now();
    loop {
        let (code, _) = shell(agent, &format!("pgrep -u {SESSION_USER} {pattern}"), LIMIT);
        if (code == Some(0)) == present {
            return;
        }
        if started.elapsed() > SESSION_TURN {
            let (_, greetd) = shell(
                agent,
                "systemctl status greetd.service --no-pager; journalctl -b -q --no-pager -u greetd | tail -n 30",
                LIMIT,
            );
            panic!("{what} within {SESSION_TURN:?}\n== greetd\n{greetd}");
        }
        sleep(Duration::from_secs(1));
    }
}

/// Ends the session the way its user does (niri quits, `niri-session` stops
/// the session's targets) and has greetd start the live session again.
fn new_session(agent: &mut Agent, session: &Session) -> Session {
    // niri may exit before it answers, so `niri msg` can fail with an EOF on
    // a quit that worked; the proof is niri ending.
    let (_, said) = in_session(
        agent,
        session,
        "niri msg action quit --skip-confirmation",
        LIMIT,
    );
    wait_for_processes(
        agent,
        "-x niri",
        false,
        &format!("niri did not end after the quit ({})", said.trim()),
    );
    wait_for_processes(agent, "-f niri-session", false, "niri-session did not end");
    // greetd runs its initial session once per start, and only without its
    // run file; the old socket must not be taken for the new compositor's.
    let (code, said) = shell(
        agent,
        &format!(
            "systemctl stop greetd.service && rm -f /run/greetd.run \
             /run/user/$(id -u {SESSION_USER})/niri*.sock && systemctl start greetd.service"
        ),
        LIMIT,
    );
    assert_eq!(code, Some(0), "greetd was not started again:\n{said}");
    wait_for_processes(agent, "-x niri", true, "no new niri session started");
    let next = wait_for_session(agent);
    wait_until_settled(agent, &next);
    next
}

/// Lays the target, the unit of the variable, the probe and the rival with
/// its drop-in, as the packages and `adopt` will (T94b, T94f).
fn lay_units(agent: &mut Agent) {
    let files = [
        (TARGET, TARGET_FILE),
        (ENVIRONMENT_UNIT, ENVIRONMENT_FILE),
        (PROBE, PROBE_FILE),
        (RIVAL, RIVAL_FILE),
        (
            "session-rival.service.d/50-rachi-session.conf",
            HOLD_OFF_FILE,
        ),
    ];
    for (name, content) in files {
        agent
            .write_file(
                &format!("/{SYSTEM_UNITS}/{name}"),
                content.as_bytes(),
                0o644,
            )
            .unwrap_or_else(|error| panic!("{name} was not laid: {error}"));
    }
    let (code, said) = shell(
        agent,
        &format!(
            "set -e; cd /{SYSTEM_UNITS}; \
             mkdir -p {TARGET}.wants graphical-session.target.wants niri.service.wants; \
             ln -sf ../{ENVIRONMENT_UNIT} {TARGET}.wants/{ENVIRONMENT_UNIT}; \
             ln -sf ../{PROBE} {TARGET}.wants/{PROBE}; \
             ln -sf ../{RIVAL} graphical-session.target.wants/{RIVAL}; \
             ln -sf ../{TARGET} {COMPOSITOR_LINK}"
        ),
        LIMIT,
    );
    assert_eq!(code, Some(0), "the links were not laid:\n{said}");
}

/// Where the session user masks the target: `~/.config/systemd/user/<target>`.
fn user_mask(agent: &mut Agent) -> String {
    let (code, home) = shell(
        agent,
        &format!("getent passwd {SESSION_USER} | cut -d: -f6"),
        LIMIT,
    );
    assert!(
        code == Some(0) && home.starts_with('/'),
        "no home of {SESSION_USER}: {home}"
    );
    format!("{home}/.config/systemd/user/{TARGET}")
}

fn reload(agent: &mut Agent, session: &Session) {
    let (code, said) = user_manager(agent, session, "daemon-reload");
    assert_eq!(code, Some(0), "the user manager did not reload:\n{said}");
}

/// Our session: the target and its units run, the variable is set and the
/// rival is skipped by its condition, not failed (fact 2).
fn assert_our_session(agent: &mut Agent, session: &Session) {
    let found = evidence(agent, session);
    println!("== our session\n{found}");
    let target = unit_state(agent, session, TARGET);
    assert_eq!(
        target.active, "active",
        "niri.service.wants did not pull {TARGET} into our session:\n{found}"
    );
    let probe = unit_state(agent, session, PROBE);
    assert_eq!(
        probe.active, "active",
        "{PROBE}, wanted by {TARGET}, does not run in our session:\n{found}"
    );
    assert!(
        has_mark(agent, session),
        "{ENVIRONMENT_UNIT} did not leave {MARK} in the user manager:\n{found}"
    );
    let rival = unit_state(agent, session, RIVAL);
    assert!(
        rival.active == "inactive" && rival.condition == "no",
        "FACT 2 (ConditionEnvironment sees set-environment, ordered by After=) does not hold: \
         {RIVAL} is {} with ConditionResult={}:\n{found}",
        rival.active,
        rival.condition
    );
    assert_eq!(
        rival.result, "success",
        "{RIVAL} was skipped but marked failed:\n{found}"
    );
}

/// A session without our target: nothing of ours, no variable, the rival runs.
fn assert_not_our_session(agent: &mut Agent, session: &Session, fact: &str) {
    let found = evidence(agent, session);
    println!("== {fact}\n{found}");
    for unit in [TARGET, ENVIRONMENT_UNIT, PROBE] {
        let state = unit_state(agent, session, unit);
        assert_ne!(
            state.active, "active",
            "{fact} does not hold: {unit} is active:\n{found}"
        );
    }
    assert!(
        !has_mark(agent, session),
        "{fact} does not hold: {MARK} is in the user manager:\n{found}"
    );
    let rival = unit_state(agent, session, RIVAL);
    assert_eq!(
        rival.active, "active",
        "{RIVAL} does not run outside our session (ConditionResult={}):\n{found}",
        rival.condition
    );
}

#[test]
#[ignore = "needs a test image, QEMU and OVMF: scripts/vmtest-live.sh runs it"]
fn session_units_stay_in_our_session() {
    let (mut scenario, mut agent) = live_machine_of("session_units_stay_in_our_session", |spec| {
        // The compositor needs a 3D card to draw on; the disk is not used.
        spec.accelerated_3d = true;
        spec.disk_gb = 1;
    });
    let first = wait_for_session(&mut agent);
    lay_units(&mut agent);
    reload(&mut agent, &first);

    let ours = new_session(&mut agent, &first);
    assert_our_session(&mut agent, &ours);

    // The variable lives as long as the target: stopped, it is gone.
    let (code, said) = user_manager(&mut agent, &ours, &format!("stop {TARGET}"));
    assert_eq!(code, Some(0), "{TARGET} did not stop:\n{said}");
    let found = evidence(&mut agent, &ours);
    let environment = unit_state(&mut agent, &ours, ENVIRONMENT_UNIT);
    assert_ne!(
        environment.active, "active",
        "{ENVIRONMENT_UNIT} is not part of {TARGET}: it outlived it:\n{found}"
    );
    assert!(
        !has_mark(&mut agent, &ours),
        "{MARK} stayed after {TARGET} stopped:\n{found}"
    );

    // Fact 1: the user masks the target, as `rachi desktop previous` will.
    let mask = user_mask(&mut agent);
    let (code, said) = shell(
        &mut agent,
        &format!(
            "sudo -u {SESSION_USER} sh -c 'mkdir -p \"$(dirname {mask})\" && ln -sf /dev/null {mask}'"
        ),
        LIMIT,
    );
    assert_eq!(code, Some(0), "the target was not masked:\n{said}");
    reload(&mut agent, &ours);
    let masked = new_session(&mut agent, &ours);
    let target = unit_state(&mut agent, &masked, TARGET);
    let found = evidence(&mut agent, &masked);
    assert_eq!(
        target.load, "masked",
        "the mask of {TARGET} did not take:\n{found}"
    );
    assert_not_our_session(
        &mut agent,
        &masked,
        "FACT 1 (a masked target pulls none of its wants)",
    );

    // Fact 3: no mask, but no link of the compositor to the target.
    let (code, said) = shell(&mut agent, &format!("rm -f {mask}"), LIMIT);
    assert_eq!(code, Some(0), "the mask was not removed:\n{said}");
    let (code, said) = shell(
        &mut agent,
        &format!("rm -f /{SYSTEM_UNITS}/{COMPOSITOR_LINK}"),
        LIMIT,
    );
    assert_eq!(code, Some(0), "the link was not removed:\n{said}");
    reload(&mut agent, &masked);
    let other = new_session(&mut agent, &masked);
    let target = unit_state(&mut agent, &other, TARGET);
    let found = evidence(&mut agent, &other);
    assert_eq!(
        target.load, "loaded",
        "{TARGET} is not an ordinary unit again:\n{found}"
    );
    assert_not_our_session(
        &mut agent,
        &other,
        "FACT 3 (without the link of the compositor none of our units starts)",
    );

    power_off(&mut scenario, agent);
}
