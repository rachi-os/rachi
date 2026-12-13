//! `agentctl` on an installed system, with a fake account: the store and the
//! master key of a user, an account added from Claude Code's files, and the
//! daemon with its socket and `status.json`.
//!
//! Needs a test image with the `rachi` package (it holds `agentctl`), QEMU and
//! OVMF, so the scenario is ignored by default; `scripts/vmtest-agentctl.sh`
//! runs it.
//!
//! The guest has no network and the image holds neither `gnome-keyring` nor
//! `python3`, so the scenario differs from the product in two places: the
//! master key is the plain file (`AGENTCTL_INSECURE_PLAIN_KEY=1`) and the
//! Anthropic address is a port nobody listens on, so the account's limits are
//! unreachable. The Secret Service and a fake Anthropic need a package of the
//! image first.

mod common;

use rachi_vmtest::Agent;
use serde_json::{Value, json};

use common::reply::{Reply, as_user, run};
use common::{Scenario, USER, ask, boot, installed_machine, power_off};

const AGENTCTL: &str = "/usr/bin/agentctl";
const UNREACHABLE: &str = "http://127.0.0.1:9";
const DAEMON_UNIT: &str = "agentctl-test";
const SWITCHES: [(&str, &str); 2] = [
    ("AGENTCTL_INSECURE_PLAIN_KEY", "1"),
    ("AGENTCTL_ANTHROPIC_URL", UNREACHABLE),
];

/// The installed system with the user's manager running: a session of the
/// user, as far as the files and the runtime directory go.
fn started() -> (Scenario, Agent) {
    let mut scenario = installed_machine("agentctl", |_| {}, |_, _| {});
    let mut agent = boot(&mut scenario);
    ask(
        &mut agent,
        &format!(
            "set -e; test -x {AGENTCTL}; loginctl enable-linger {USER}; \
             systemctl start user@$(id -u {USER}).service; \
             timeout 240 systemctl is-system-running --wait || true"
        ),
    );
    (scenario, agent)
}

fn user_shell(agent: &mut Agent, script: &str) -> String {
    let reply = as_user(agent, &["sh", "-c", script]);
    assert_eq!(reply.code, Some(0), "{reply}");
    reply.stdout.trim().to_owned()
}

fn agentctl(agent: &mut Agent, arguments: &[&str]) -> Reply {
    let switches: Vec<String> = SWITCHES
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    let mut argv = vec!["env"];
    argv.extend(switches.iter().map(String::as_str));
    argv.extend([AGENTCTL, "--json"]);
    argv.extend(arguments);
    as_user(agent, &argv)
}

/// What Claude Code leaves in the home of a signed-in user, with fake tokens.
fn sign_in(agent: &mut Agent, name: &str) {
    let credentials = json!({"claudeAiOauth": {
        "accessToken": format!("sk-ant-oat-test-{name}"),
        "refreshToken": format!("sk-ant-ort-test-{name}"),
        "expiresAt": 9_999_999_999_999_i64,
        "scopes": ["user:inference"],
        "subscriptionType": "max",
        "rateLimitTier": "default_claude_max_5x",
    }});
    let profile = json!({"theme": "dark", "oauthAccount": {
        "accountUuid": format!("uuid-{name}"),
        "emailAddress": format!("{name}@example.com"),
        "organizationName": format!("{name} org"),
        "displayName": name,
        "organizationType": "claude_max",
        "billingType": "stripe",
        "subscriptionCreatedAt": "2026-02-03T08:00:00Z",
    }});
    user_shell(
        agent,
        &format!(
            "mkdir -p ~/.claude; cat > ~/.claude/.credentials.json <<'EOF'\n{credentials}\nEOF\n\
             cat > ~/.claude.json <<'EOF'\n{profile}\nEOF"
        ),
    );
}

fn start_daemon(agent: &mut Agent) {
    let switches: Vec<String> = SWITCHES
        .iter()
        .map(|(name, value)| format!("--setenv={name}={value}"))
        .collect();
    let unit = format!("--unit={DAEMON_UNIT}");
    let machine = format!("--machine={USER}@");
    let mut argv = vec![
        "systemd-run",
        &machine,
        "--user",
        &unit,
        "--collect",
        "--quiet",
    ];
    argv.extend(switches.iter().map(String::as_str));
    argv.extend([AGENTCTL, "daemon"]);
    let started = run(agent, &argv);
    assert_eq!(started.code, Some(0), "{started}");
}

/// Waits in the user's session until `condition` holds.
fn wait_for(agent: &mut Agent, what: &str, condition: &str) {
    let script = format!("for _ in $(seq 100); do {condition} && exit 0; sleep 0.2; done; exit 1");
    let reply = as_user(agent, &["sh", "-c", &script]);
    assert_eq!(reply.code, Some(0), "no {what}: {reply}");
}

fn print_daemon(agent: &mut Agent) {
    let said = ask(
        agent,
        &format!(
            "journalctl --boot --no-pager -o short-monotonic _SYSTEMD_USER_UNIT={DAEMON_UNIT}.service | tail -30; true"
        ),
    );
    println!("== the daemon\n{said}");
}

#[test]
#[ignore = "installs a system in a VM: scripts/vmtest-agentctl.sh runs it"]
fn agentctl_fake_account() {
    let (mut scenario, mut agent) = started();

    let created = agentctl(&mut agent, &["init"]).data();
    assert_eq!(created, json!({"initialized": true, "created": true}));
    let again = agentctl(&mut agent, &["init"]).data();
    assert_eq!(again["created"], false, "{again}");
    user_shell(&mut agent, "test -s ~/.local/share/agentctl/master.key");

    sign_in(&mut agent, "alice");
    let added = agentctl(&mut agent, &["add", "alice"]).data();
    assert_eq!(added["active"], "alice", "{added}");
    let alice = &added["accounts"][0];
    assert_eq!(alice["name"], "alice", "{added}");
    let usage = alice["usageStatus"].as_str().expect("a usage status");
    assert!(usage.starts_with("no connection"), "{usage}");
    let status = agentctl(&mut agent, &["status"]).data();
    assert_eq!(
        status["accounts"][0]["email"], "alice@example.com",
        "{status}"
    );
    // The store holds the login encrypted and the status holds none.
    user_shell(&mut agent, "! grep -rqa sk-ant ~/.local/share/agentctl");
    assert!(!status.to_string().contains("sk-ant"), "{status}");

    start_daemon(&mut agent);
    wait_for(
        &mut agent,
        "socket",
        "test -S \"$XDG_RUNTIME_DIR/rachi/agentctl.sock\"",
    );
    wait_for(
        &mut agent,
        "status.json",
        "test -s \"$XDG_RUNTIME_DIR/agentctl/status.json\"",
    );
    let asked = agentctl(&mut agent, &["status", "--daemon"]).data();
    assert_eq!(asked["active"], "alice", "{asked}");
    assert_eq!(asked["locked"], false, "{asked}");
    let file = user_shell(
        &mut agent,
        "f=$XDG_RUNTIME_DIR/agentctl/status.json; stat -c %a $f; \
         if grep -q sk-ant $f; then echo token; else echo clean; fi",
    );
    assert_eq!(file, "600\nclean");
    let on_disk: Value = serde_json::from_str(&user_shell(
        &mut agent,
        "cat $XDG_RUNTIME_DIR/agentctl/status.json",
    ))
    .expect("status.json is one JSON document");
    assert_eq!(on_disk["active"], "alice");
    print_daemon(&mut agent);

    let stopped = run(
        &mut agent,
        &[
            "systemctl",
            &format!("--machine={USER}@"),
            "--user",
            "stop",
            DAEMON_UNIT,
        ],
    );
    assert_eq!(stopped.code, Some(0), "{stopped}");
    wait_for(
        &mut agent,
        "gone socket",
        "! test -e \"$XDG_RUNTIME_DIR/rachi/agentctl.sock\" && ! test -e \"$XDG_RUNTIME_DIR/agentctl/status.json\"",
    );
    let failed = ask(&mut agent, "systemctl --failed --no-legend");
    assert!(failed.is_empty(), "failed units:\n{failed}");

    power_off(&mut scenario, agent);
}
