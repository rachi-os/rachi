//! Plugins and the daemon of the window manager in a live session: a fixture
//! plugin laid out where a package of our repository lays one, installed and
//! enabled by the session user, and `rachi-wmd` of the working copy (no
//! package starts it yet).

use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_paths::SystemPaths;
use rachi_vmtest::Agent;
use serde_json::Value;

use super::session::{Session, in_session, user_manager};
use super::{ask, shell};

const LIMIT: Duration = Duration::from_secs(60);
/// Where a scenario puts the programs of the working copy that no package has.
pub const PROGRAM_DIRECTORY: &str = "/usr/local/bin";
/// Where the scenario leaves the scripts for the services of the fixtures.
pub const PROBES: &str = "/srv/rachi-plugin-probe";
pub const SERVICE: &str = include_str!("../fixtures/plugin-probe/run");

/// Where a package of our repository lays plugin `plugin`.
pub fn package_of(plugin: &str) -> String {
    let packages = SystemPaths::default().plugin_packages_dir();
    packages.join(plugin).display().to_string()
}

pub fn unit_of(plugin: &str) -> String {
    format!("rachi-plugin@{plugin}.service")
}

pub fn manifest(plugin: &str, version: &str, permissions: &str) -> String {
    format!(
        r#"{{"schemaVersion":1,"id":"{plugin}","version":"{version}","api":"1","kinds":["service"],"services":[{{"exec":"run","unit":"user"}}],"permissions":{permissions}}}"#
    )
}

/// Lays the plugin out as a package of our repository does.
pub fn package(agent: &mut Agent, plugin: &str, version: &str, permissions: &str) {
    let directory = package_of(plugin);
    ask(
        agent,
        &format!("mkdir -p {directory}/service {PROBES}/{plugin}"),
    );
    agent
        .write_file(
            &format!("{directory}/manifest.json"),
            manifest(plugin, version, permissions).as_bytes(),
            0o644,
        )
        .expect("the manifest is written");
    agent
        .write_file(
            &format!("{directory}/service/run"),
            SERVICE.as_bytes(),
            0o755,
        )
        .expect("the service is written");
}

/// A command of the session user that must print one JSON document.
pub fn user_json(agent: &mut Agent, session: &Session, command: &str) -> (Option<i32>, Value) {
    let script = format!("{} {command} 2>/dev/null", session.as_user());
    let (code, said) = shell(agent, &script, LIMIT);
    println!("== {command} (code {code:?})\n{said}");
    let document = serde_json::from_str(&said)
        .unwrap_or_else(|cause| panic!("`{command}` printed no JSON ({cause}):\n{said}"));
    (code, document)
}

/// `rachi-wmd` of the working copy in the session, on the system's own module lists.
pub fn start_wmd(agent: &mut Agent, session: &Session) {
    let (code, said) = shell(agent, "rachi module enable wm.niri --json", LIMIT);
    println!("== rachi module enable wm.niri (code {code:?})\n{said}");
    ask(
        agent,
        &format!(
            "{} RACHI_NIRI_BRIDGE={PROGRAM_DIRECTORY}/rachi-niri-bridge setsid \
             {PROGRAM_DIRECTORY}/rachi-wmd --no-layoutd </dev/null >/tmp/rachi-wmd.log 2>&1 &",
            session.as_user()
        ),
    );
    let started = Instant::now();
    loop {
        let (code, said) = in_session(agent, session, "rachi wm state --json", LIMIT);
        if code == Some(0) {
            return;
        }
        assert!(
            started.elapsed() < LIMIT,
            "rachi-wmd did not answer within {LIMIT:?}:\n{said}\n{}",
            ask(agent, "tail -n 30 /tmp/rachi-wmd.log")
        );
        sleep(Duration::from_secs(1));
    }
}

pub fn install_and_enable(agent: &mut Agent, session: &Session, plugin: &str) {
    let (code, _) = user_json(
        agent,
        session,
        &format!("rachi plugin install {} --json", package_of(plugin)),
    );
    assert_eq!(code, Some(0), "{plugin} was not installed");
    // Installed is not started (05.3).
    let (_, state) = user_manager(agent, session, &format!("is-active {}", unit_of(plugin)));
    assert_eq!(
        state, "inactive",
        "the service of {plugin} runs before enable"
    );
    let script = format!(
        "{} rachi plugin enable {plugin} --json 2>&1",
        session.as_user_of_the_manager()
    );
    let (code, said) = shell(agent, &script, LIMIT);
    println!("== rachi plugin enable {plugin} (code {code:?})\n{said}");
    assert_eq!(code, Some(0), "{plugin} was not enabled:\n{said}");
    let (_, state) = user_manager(agent, session, &format!("is-active {}", unit_of(plugin)));
    assert_eq!(state, "active", "the service of {plugin} does not run");
}
