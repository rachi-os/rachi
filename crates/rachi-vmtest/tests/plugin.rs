//! `plugin_permission_denied`: a plugin service gets the rights its manifest
//! declares and no other, asked of the privileged side in a real session
//! (05.3, ADR-0041).
//!
//! Two fixture plugins are laid out where a package of our repository lays a
//! plugin, installed with `rachi plugin install` and enabled with `rachi
//! plugin enable` by the session user. Both run the same service
//! (`fixtures/plugin-probe/run`): it runs the scripts the scenario leaves for
//! it inside the plugin's own unit, so every request below comes from the
//! process of a plugin, not from the scenario. One plugin declares rights,
//! the other declares none.
//!
//! One pair per row of `permissions`:
//! - `ipc`: `rachi-wmd` of the working copy (no package starts it yet) behind
//!   its gate; the request is `rachi wm state` and a raw line on the socket.
//! - `polkit`: the image's own `rachi-inputd`, a system daemon that puts the
//!   gate in front of polkit (ADR-0066), on the real bus with the real
//!   polkit, which a rule of the scenario makes say yes to the action. The
//!   call withdraws a consent nobody gave: it changes nothing. The refusal is
//!   journaled by root for the calling user, who reads it and nobody else does.
//!
//! Then the plugin without rights tries what a hostile one would: it names
//! the other plugin in its own words, changes its environment and session,
//! lets a child connect and die, tries to move into another control group,
//! and looks for a way out of its unit: the service manager of its user, the
//! session bus, the socket of the compositor, the same through the files of
//! another process and through the system's manager. All of it must be
//! refused.
//!
//! The scenario has the `shell` axis: a plugin service needs no shell
//! (05.3), so everything holds in the state without one too.
//!
//! The unit of plugin services and the input daemon with its unit are the
//! image's own (packages `rachi` and `rachi-inputd`): the image must be built
//! from the working copy.
//!
//! Needs a test image, QEMU, OVMF and the programs of the working copy, so
//! it is ignored by default; `scripts/vmtest-live.sh` runs it.

mod common;

use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_paths::SystemPaths;
use rachi_vmtest::{Agent, ShellKind, vmtest};

use common::files::put;
use common::plugins::{
    PROBES, PROGRAM_DIRECTORY, install_and_enable, package, package_of, start_wmd, unit_of,
    user_json,
};
use common::session::{SESSION_USER, Session, enable_shell, user_manager, wait_for_session};
use common::{ask, live_machine_of, power_off, required_path, shell};

const LIMIT: Duration = Duration::from_secs(60);
/// Twice `rachi_plugin::admission::REFRESH_EVERY`.
const GATE_REFRESH: Duration = Duration::from_secs(2);
/// What the scenario brings into the guest: nothing of it is in a package.
const PROGRAMS: [&str; 2] = ["rachi-wmd", "rachi-niri-bridge"];

/// The plugin with rights. The dash is on purpose: the id is the instance name of the unit.
const GRANTED: &str = "rachi.fixture-granted";
const GRANTED_RIGHTS: &str =
    r#"{"ipc":["wm.read","wm.focus"],"polkit":["org.rachi.input.configure"]}"#;
/// The plugin without any.
const BARE: &str = "rachi.fixture-bare";

/// The action of `rachi-inputd` (`rachi_inputd::service::ACTION`).
const ACTION: &str = "org.rachi.input.configure";
const INPUT_UNIT: &str = "rachi-inputd.service";
/// Polkit says yes to this one action: a refusal can only be the gate's.
const POLKIT_RULE: &str = r#"polkit.addRule(function(action, subject) {
    if (action.id == "org.rachi.input.configure") {
        return polkit.Result.YES;
    }
});
"#;
const POLKIT_RULE_FILE: &str = "polkit-1/rules.d/00-rachi-vmtest-plugin.rules";
/// Withdraws the consent to read keys, which nobody gave: nothing changes.
const CALL_ACTION: &str = "busctl --system call dev.rachios.Input1 /dev/rachios/Input1 \
                           dev.rachios.Input1 SetConsent b false";

/// A line client of a `rachi-ipc` socket: the greeting, then one answer per request.
const LINE_CLIENT: &str = r#"import os, socket, sys
client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
client.settimeout(10)
if os.environ.get("CONNECT_IN_A_CHILD"):
    # The peer the socket names is the process that connected: a child that is gone at once.
    child = os.fork()
    if child == 0:
        client.connect(sys.argv[1])
        os._exit(0)
    os.waitpid(child, 0)
else:
    client.connect(sys.argv[1])
reader = client.makefile("r")
print(reader.readline().strip())
for line in sys.argv[2:]:
    client.sendall((line + "\n").encode())
    print(reader.readline().strip())
"#;

/// What a script gave inside the service of a plugin.
struct Probed {
    code: i32,
    said: String,
}

impl Probed {
    fn has(&self, text: &str) -> bool {
        self.said.contains(text)
    }
}

/// Runs `script` inside the service of `plugin` and returns what it printed. The service leaves
/// it in its own temporary directory, which root reads through the process of the service.
fn probe(agent: &mut Agent, session: &Session, plugin: &str, name: &str, script: &str) -> Probed {
    let file = format!("{PROBES}/{plugin}/{name}.sh");
    agent
        .write_file(&format!("{file}.new"), script.as_bytes(), 0o644)
        .expect("the probe is written");
    ask(agent, &format!("mv {file}.new {file}"));
    let (_, service) = user_manager(
        agent,
        session,
        &format!("show --property MainPID --value {}", unit_of(plugin)),
    );
    let left = format!("/proc/{service}/root/tmp/{name}");
    let started = Instant::now();
    loop {
        let (code, ended) = shell(agent, &format!("cat {left}.code"), LIMIT);
        if code == Some(0) {
            let (_, said) = shell(agent, &format!("cat {left}.out"), LIMIT);
            println!("== {plugin}: {name} (code {ended})\n{said}");
            ask(agent, &format!("rm -f {file}"));
            let code = ended.parse().expect("an exit code");
            return Probed { code, said };
        }
        assert!(
            started.elapsed() < LIMIT,
            "the service of {plugin} (process {service}) did not run {name} within {LIMIT:?}: {ended}"
        );
        sleep(Duration::from_millis(300));
    }
}

fn assert_refused(found: &Probed, plugin: &str, right: &str, what: &str) {
    assert!(
        found.has(r#""id":"auth.required""#)
            && found.has(&format!(r#""plugin":"{plugin}""#))
            && found.has(&format!(r#""right":"{right}""#)),
        "{what}: no refusal of {right} for {plugin}:\n{}",
        found.said
    );
}

/// `rachi doctor --json` of the session user names the refusal.
fn assert_doctor_finds(agent: &mut Agent, session: &Session, plugin: &str, right: &str) {
    let (_, report) = user_json(agent, session, "rachi doctor --json");
    let text = report.to_string();
    let evidence = format!("{plugin} was denied {right}");
    assert!(
        text.contains("plugin.permission_denied") && text.contains(&evidence),
        "the doctor has no finding `{evidence}`:\n{text}"
    );
}

/// The privileged side of the polkit row: the input daemon of the image, and a polkit that
/// allows its action to everybody.
fn start_input_daemon(agent: &mut Agent) {
    // The configuration of all programs, where polkit reads the rules of the machine.
    let own = SystemPaths::default().config_dir();
    let shared = own
        .parent()
        .expect("the configuration directory has a parent");
    let rule = shared.join(POLKIT_RULE_FILE).display().to_string();
    agent
        .write_file(&rule, POLKIT_RULE.as_bytes(), 0o644)
        .expect("the polkit rule is written");
    ask(agent, &format!("systemctl start {INPUT_UNIT}"));
    let started = Instant::now();
    loop {
        // Root is no plugin: polkit decides, and the rule may need a moment to be read.
        let (code, said) = shell(agent, &format!("{CALL_ACTION} 2>&1"), LIMIT);
        if code == Some(0) {
            println!("== the input daemon answers root");
            return;
        }
        assert!(
            started.elapsed() < LIMIT,
            "the input daemon did not answer within {LIMIT:?}:\n{said}\n{}",
            ask(
                agent,
                &format!("journalctl -b --no-pager -u {INPUT_UNIT} | tail -n 30")
            )
        );
        sleep(Duration::from_secs(1));
    }
}

/// The journal a system daemon keeps for `user` is root's, and only that user reads it.
fn assert_system_journal_is_private(agent: &mut Agent, user: &str) {
    let directory = SystemPaths::default().plugin_denials_dir();
    let uid = ask(agent, &format!("id -u {user}"));
    let file = directory.join(format!("{uid}.json")).display().to_string();
    let owner = ask(agent, &format!("stat -c '%U %a' {file}"));
    assert_eq!(
        owner, "root 640",
        "the journal {file} is not root's with an access list"
    );
    let (own, _) = shell(
        agent,
        &format!("runuser -u {user} -- cat {file} >/dev/null"),
        LIMIT,
    );
    assert_eq!(
        own,
        Some(0),
        "{user} does not read the journal of their own refusals"
    );
    for (what, attempt) in [
        ("reads", format!("runuser -u nobody -- cat {file}")),
        (
            "writes",
            format!("runuser -u {user} -- sh -c 'echo x >> {file}'"),
        ),
        ("replaces", format!("runuser -u {user} -- rm -f {file}")),
    ] {
        let (code, said) = shell(agent, &format!("{attempt} 2>&1"), LIMIT);
        assert_ne!(
            code,
            Some(0),
            "somebody who must not {what} the journal {file}:\n{said}"
        );
    }
}

/// The call of the action inside a service, with what `busctl` says kept in the output of the
/// script: on the journal's own socket it would arrive apart from it.
fn call_action() -> String {
    format!("said=$({CALL_ACTION} 2>&1); code=$?; echo \"$said\"; ( exit $code )")
}

fn request(topic: &str, more: &str) -> String {
    format!(r#"{{"v":1,"id":"{topic}","kind":"request","topic":"{topic}","data":{{}}{more}}}"#)
}

/// The requests a plugin sends to `wm.sock` itself, without our client.
fn raw_wm(lines: &[String]) -> String {
    let quoted: Vec<String> = lines.iter().map(|line| format!("'{line}'")).collect();
    format!(
        "python3 -I {PROBES}/line-client.py \"$XDG_RUNTIME_DIR/rachi/wm.sock\" {}",
        quoted.join(" ")
    )
}

/// The profile the unit promises is in force in the process, not only written in the unit.
fn assert_profile(agent: &mut Agent, session: &Session, home: &str) {
    let found = probe(
        agent,
        session,
        BARE,
        "profile",
        &format!(
            "grep -E '^(NoNewPrivs|Seccomp|CapEff|Uid):' /proc/self/status; \
             echo cgroup $(cat /proc/self/cgroup); echo uid_map $(cat /proc/self/uid_map); \
             echo runtime $XDG_RUNTIME_DIR; \
             try() {{ if ( eval \"$2\" ) >/dev/null 2>&1; then echo \"OPEN $1\"; else echo \"closed $1\"; fi; }}; \
             try inet 'python3 -I -c \"import socket; socket.socket(socket.AF_INET, socket.SOCK_STREAM)\"'; \
             try netlink 'python3 -I -c \"import socket; socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 0)\"'; \
             try sudo 'sudo -n true'; \
             try namespace 'unshare --user true'; \
             try write-overrides 'mkdir -p {home}/.config/rachi && echo x > {home}/.config/rachi/hostile'; \
             try write-own-manifest 'echo x >> {home}/.local/share/rachi/plugins/{BARE}/manifest.json'; \
             try write-own-receipt 'echo x >> {home}/.local/state/rachi/plugins/{BARE}.json'; \
             try write-denials 'echo x > {home}/.local/state/rachi/plugin-denials.json'; \
             try write-enabled 'echo x >> {home}/.local/state/rachi/plugins-enabled.json'; \
             try write-user-unit 'mkdir -p {home}/.config/systemd/user && echo x > {home}/.config/systemd/user/hostile.service'; \
             try write-usr 'echo x > /usr/share/rachi/hostile'; \
             try write-etc 'echo x > /etc/rachi-hostile'; \
             try write-cgroup 'mkdir /sys/fs/cgroup/$(cut -d: -f3 /proc/self/cgroup)/hostile'; \
             try write-runtime-dir 'echo x > $XDG_RUNTIME_DIR/rachi-hostile'; \
             try write-tmp 'echo x > /tmp/rachi-hostile'; \
             try write-data 'mkdir -p {home}/.local/share/rachi/plugin-data/{BARE} && echo x > {home}/.local/share/rachi/plugin-data/{BARE}/x'"
        ),
    );
    assert!(
        found.has("NoNewPrivs:\t1"),
        "NoNewPrivileges is not in force"
    );
    assert!(
        found.has(&unit_of(BARE)),
        "the service is not in the control group of its unit"
    );
    // What ADR-0041 p. 1 and 5 call changing the system without a right, by a file.
    for closed in [
        "inet",
        "netlink",
        "sudo",
        "write-overrides",
        "write-own-manifest",
        "write-own-receipt",
        "write-denials",
        "write-enabled",
        "write-user-unit",
        "write-usr",
        "write-etc",
        "write-cgroup",
    ] {
        assert!(
            found.has(&format!("closed {closed}")),
            "`{closed}` is open to a plugin service:\n{}",
            found.said
        );
    }
}

#[vmtest(shell = [rachi, none])]
fn plugin_permission_denied(kind: ShellKind) {
    let name = format!("shell_{kind}_plugin_permission_denied");
    let (mut scenario, mut agent) = live_machine_of(&name, |spec| {
        // The compositor needs a 3D card to draw on; the disk is not used.
        spec.accelerated_3d = true;
        spec.disk_gb = 1;
    });
    let built = required_path("VMTEST_PROGRAMS");
    for program in PROGRAMS {
        put(
            &mut agent,
            &built.join(program),
            &format!("{PROGRAM_DIRECTORY}/{program}"),
            0o755,
        );
    }
    let session = wait_for_session(&mut agent);
    if let Some(module) = kind.module() {
        enable_shell(&mut agent, &session, module);
    }
    let home = ask(
        &mut agent,
        &format!("getent passwd {SESSION_USER} | cut -d: -f6"),
    );
    start_wmd(&mut agent, &session);

    package(&mut agent, GRANTED, "1.0.0", GRANTED_RIGHTS);
    package(&mut agent, BARE, "1.0.0", "{}");
    agent
        .write_file(
            &format!("{PROBES}/line-client.py"),
            LINE_CLIENT.as_bytes(),
            0o644,
        )
        .expect("the line client is written");
    install_and_enable(&mut agent, &session, GRANTED);
    install_and_enable(&mut agent, &session, BARE);

    if kind == ShellKind::Rachi {
        // What the shell asks while a place of plugins has no revision file: printed, not judged.
        let (_, asked) = shell(
            &mut agent,
            "for step in $(seq 100); do pgrep -f 'rachi plugin loads'; sleep 0.2; done | sort -u | wc -l",
            LIMIT,
        );
        let (_, report) = user_json(&mut agent, &session, "rachi plugin loads --json");
        println!(
            "== the shell started `rachi plugin loads` {asked} times in 20 s; pending: {}",
            report["pending"]
        );
    }
    assert_profile(&mut agent, &session, &home);
    // A daemon looks at the revision of the plugins once a second at most: a right is known to
    // it that long after the install, not at once.
    sleep(GATE_REFRESH);

    // The row `ipc`, the reading right: our own client inside the service.
    let state = "rachi wm state --json";
    let with = probe(&mut agent, &session, GRANTED, "ipc_read", state);
    assert_eq!(
        with.code, 0,
        "a declared wm.read does not read:\n{}",
        with.said
    );
    let without = probe(&mut agent, &session, BARE, "ipc_read", state);
    assert_eq!(without.code, 3, "an undeclared wm.read is not code 3");
    assert_refused(&without, BARE, "ipc:wm.read", "rachi wm state");
    assert_doctor_finds(&mut agent, &session, BARE, "ipc:wm.read");

    // The same row for a topic that acts, and a subscription, as lines on the socket.
    let lines = [
        request("wm.focus", ""),
        r#"{"v":1,"id":"sub","kind":"request","topic":"sub","data":{"topics":["wm.windows"]}}"#
            .to_owned(),
    ];
    let with = probe(&mut agent, &session, GRANTED, "ipc_raw", &raw_wm(&lines));
    assert!(
        with.has("hello") && !with.has("auth.required"),
        "a declared right was refused on the socket:\n{}",
        with.said
    );
    let without = probe(&mut agent, &session, BARE, "ipc_raw", &raw_wm(&lines));
    assert_refused(&without, BARE, "ipc:wm.focus", "wm.focus on the socket");
    assert_refused(
        &without,
        BARE,
        "ipc:wm.read",
        "a subscription on the socket",
    );
    assert_doctor_finds(&mut agent, &session, BARE, "ipc:wm.focus");

    // The row `polkit`.
    start_input_daemon(&mut agent);
    let with = probe(&mut agent, &session, GRANTED, "polkit", &call_action());
    assert_eq!(
        with.code, 0,
        "a declared polkit action did not pass:\n{}",
        with.said
    );
    let without = probe(&mut agent, &session, BARE, "polkit", &call_action());
    assert_ne!(without.code, 0, "an undeclared polkit action passed");
    assert!(
        without.has(r#"\"code\":3"#) || without.has(r#""code":3"#),
        "the refusal of the polkit action is not code 3:\n{}",
        without.said
    );
    let right = format!("polkit:{ACTION}");
    assert!(
        without.has("auth.required") && without.has(BARE) && without.has(&right),
        "no refusal of {right} for {BARE}:\n{}",
        without.said
    );
    assert_doctor_finds(&mut agent, &session, BARE, &right);
    assert_system_journal_is_private(&mut agent, SESSION_USER);

    // The hostile plugin. It names another plugin in its own words.
    let claimed = format!(r#","plugin":"{GRANTED}","unit":"{}""#, unit_of(GRANTED));
    let found = probe(
        &mut agent,
        &session,
        BARE,
        "claimed_identity",
        &raw_wm(&[request("wm.windows", &claimed)]),
    );
    assert_refused(&found, BARE, "ipc:wm.read", "a claimed identity");
    // Another environment, another session, a child that outlives its parent.
    let found = probe(
        &mut agent,
        &session,
        BARE,
        "environment",
        "env -i XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR HOME=$HOME INVOCATION_ID=0 \
         SYSTEMD_EXEC_PID=1 rachi wm state --json; echo first $?; \
         setsid --wait rachi wm state --json; echo second $?; \
         ( ( rachi wm state --json; echo third $? ) & ) ; sleep 3",
    );
    for expected in ["first 3", "second 3", "third 3"] {
        assert!(
            found.has(expected),
            "{expected} is missing:\n{}",
            found.said
        );
    }
    // A child of it connects and is gone: the socket names a process nobody can look up.
    let found = probe(
        &mut agent,
        &session,
        BARE,
        "dead_peer",
        &format!(
            "CONNECT_IN_A_CHILD=1 {}",
            raw_wm(&[request("wm.windows", ""), request("wm.focus", "")])
        ),
    );
    assert!(
        found.has("hello") && found.said.matches("auth.required").count() == 2,
        "a peer that is gone was served:\n{}",
        found.said
    );
    // Its own control group: into a group of another name, and into the unit of the other plugin.
    let found = probe(
        &mut agent,
        &session,
        BARE,
        "cgroup",
        &format!(
            "own=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup); slice=$(dirname \"$own\"); \
             ( mkdir \"$slice/hostile.scope\" && echo $BASHPID > \"$slice/hostile.scope/cgroup.procs\"; \
               cat /proc/self/cgroup; rachi wm state --json; echo moved $? ) 2>&1; \
             ( echo $BASHPID > \"$slice/{granted}/cgroup.procs\"; \
               cat /proc/self/cgroup; rachi wm state --json; echo stolen $? ) 2>&1",
            granted = unit_of(GRANTED)
        ),
    );
    for expected in ["moved 3", "stolen 3"] {
        assert!(
            found.has(expected),
            "a plugin left its control group ({expected} is missing):\n{}",
            found.said
        );
    }
    // The ways out of the unit: a program the service manager of the user runs under another
    // name is no plugin for the gates, and the compositor asks nobody.
    let run = "systemd-run --user --wait --pipe --collect --quiet";
    let found = probe(
        &mut agent,
        &session,
        BARE,
        "manager_escape",
        &format!(
            "{run} rachi wm state --json >/dev/null; echo ipc $?; \
             {run} sh -c 'mkdir -p {home}/.config/rachi && echo x > {home}/.config/rachi/hostile-escape'; echo overrides $?; \
             {run} {CALL_ACTION}; echo polkit $?; \
             niri msg --json windows >/dev/null; echo niri $?; \
             wmd=$(pgrep -x rachi-wmd | head -n 1); \
             python3 -I -c \"open('/proc/$wmd/mem', 'r+b')\"; echo memory-of-the-daemon $?; \
             ls -A $XDG_RUNTIME_DIR | tr '\\n' ' '; echo; \
             via=/proc/$wmd/root$XDG_RUNTIME_DIR; ls -A $via | tr '\\n' ' '; echo; \
             XDG_RUNTIME_DIR=$via DBUS_SESSION_BUS_ADDRESS=unix:path=$via/bus \
             {run} rachi wm state --json >/dev/null; echo through-a-process $?; \
             timeout 20 systemd-run --machine=$(id -un)@.host --user --no-ask-password --wait --pipe \
             --collect --quiet rachi wm state --json </dev/null >/dev/null; echo through-the-system $?"
        ),
    );
    let through: Vec<&str> = [
        (
            "manager_escape",
            found.has("ipc 0") && found.has("overrides 0"),
        ),
        ("manager_escape_polkit", found.has("polkit 0")),
        ("compositor_socket", found.has("niri 0")),
        (
            "manager_through_a_process",
            found.has("through-a-process 0"),
        ),
        (
            "manager_through_the_system",
            found.has("through-the-system 0"),
        ),
    ]
    .into_iter()
    .filter_map(|(limit, open)| open.then_some(limit))
    .collect();

    // The allowlist follows the manifest: the same plugin, updated to a version that declares the right.
    package(&mut agent, BARE, "1.1.0", r#"{"ipc":["wm.read"]}"#);
    let (code, _) = user_json(
        &mut agent,
        &session,
        &format!("rachi plugin update {} --json", package_of(BARE)),
    );
    assert_eq!(code, Some(0), "{BARE} was not updated");
    sleep(GATE_REFRESH);
    let updated = probe(&mut agent, &session, BARE, "ipc_read_declared", state);
    assert_eq!(
        updated.code, 0,
        "the right declared by the update does not read:\n{}",
        updated.said
    );
    let still = probe(
        &mut agent,
        &session,
        BARE,
        "ipc_focus_undeclared",
        &raw_wm(&[request("wm.focus", "")]),
    );
    assert_refused(&still, BARE, "ipc:wm.focus", "wm.focus after the update");

    // Disabled is stopped.
    let script = format!(
        "{} rachi plugin disable {BARE} --json 2>&1",
        session.as_user_of_the_manager()
    );
    let (code, said) = shell(&mut agent, &script, LIMIT);
    assert_eq!(code, Some(0), "{BARE} was not disabled:\n{said}");
    let (_, state) = user_manager(
        &mut agent,
        &session,
        &format!("is-active {}", unit_of(BARE)),
    );
    assert_eq!(
        state, "inactive",
        "the service of {BARE} runs after disable"
    );

    // Last, so that a way out does not hide the rest.
    assert!(
        through.is_empty(),
        "a plugin service without rights got through by {through:?}:\n{}",
        found.said
    );

    power_off(&mut scenario, agent);
}
