//! The contract of exit codes: every command, every code it can give, and one `error`
//! object whenever it refuses. The binary runs in a sandbox with fake files and a fake
//! server; no row touches the real machine or the network.

mod common;

use std::collections::BTreeSet;
use std::process::Output;

use agentctl_providers::claude_code::service::ERRORS as SERVICE_ERRORS;
use common::World;
use common::server::Mode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use rachi_agent::{ErrorCatalog, ExitCode};
use serde_json::Value;

#[derive(Clone, Copy)]
enum Answer {
    /// The command's own document.
    Data,
    /// The envelope with this error id.
    Refused(&'static str),
}

#[derive(Clone, Copy)]
struct Row {
    arguments: &'static [&'static str],
    code: u8,
    answer: Answer,
    world: fn(&World),
}

const fn gives(arguments: &'static [&'static str], code: u8) -> Row {
    Row {
        arguments,
        code,
        answer: Answer::Data,
        world: bare,
    }
}

const fn refuses(arguments: &'static [&'static str], code: u8, id: &'static str) -> Row {
    Row {
        arguments,
        code,
        answer: Answer::Refused(id),
        world: bare,
    }
}

impl Row {
    const fn on(mut self, world: fn(&World)) -> Self {
        self.world = world;
        self
    }
}

fn bare(_world: &World) {}

fn initialized(world: &World) {
    world.initialize_store();
}

fn foreign_key(world: &World) {
    world.initialize_store();
    world.replace_key();
}

fn signed_in(world: &World) {
    world.initialize_store();
    world.sign_in("alice");
}

fn alice_saved(world: &World) {
    signed_in(world);
    assert_json_ok(&world.agentctl(&["add", "alice"]), ExitCode::Ok);
}

fn alice_saved_and_bob_signed_in(world: &World) {
    alice_saved(world);
    world.sign_in("bob");
}

fn alice_and_bob_saved(world: &World) {
    alice_saved_and_bob_signed_in(world);
    assert_json_ok(&world.agentctl(&["add", "bob"]), ExitCode::Ok);
}

fn the_token_is_revoked(world: &World) {
    signed_in(world);
    world.server.set_mode(Mode::Revoked);
    assert_json_ok(&world.agentctl(&["add", "alice"]), ExitCode::Ok);
}

/// Something that is not a socket where the daemon would make its own: it must not be removed.
fn a_file_in_the_socket_place(world: &World) {
    let run = world.data.parent().unwrap().join("run");
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(run.join("agentctl.sock"), "not a socket").unwrap();
}

const TABLE: &[Row] = &[
    gives(&["providers"], 0),
    refuses(&["providers", "--no-such-flag"], 2, "input.invalid"),
    gives(&["init"], 0),
    gives(&["init"], 0).on(initialized),
    refuses(&["init"], 1, "store.bad_key").on(foreign_key),
    refuses(&["share", "--for", "dev"], 6, "module.unsupported"),
    refuses(&["share", "--for", "other"], 2, "input.invalid"),
    refuses(&["share"], 2, "input.invalid"),
    gives(&["list"], 0),
    gives(&["list", "--provider", "claude-code"], 0).on(alice_saved),
    refuses(&["list", "--provider", "nobody"], 2, "input.invalid"),
    refuses(&["add", "alice"], 1, "store.not_initialized"),
    refuses(&["add", "alice"], 1, "provider.not_signed_in").on(initialized),
    gives(&["add", "alice"], 0).on(signed_in),
    refuses(&["add", "bad name"], 2, "input.invalid").on(signed_in),
    refuses(&["add"], 2, "input.invalid").on(signed_in),
    refuses(&["add", "other"], 2, "input.invalid").on(alice_saved),
    refuses(&["add", "alice"], 2, "input.invalid").on(alice_saved_and_bob_signed_in),
    gives(&["add", "alice", "--replace"], 0).on(alice_saved_and_bob_signed_in),
    gives(&["remove", "bob"], 0).on(alice_and_bob_saved),
    refuses(&["remove", "bob"], 2, "store.not_found").on(alice_saved),
    refuses(&["remove", "bob"], 1, "store.not_initialized"),
    gives(&["use", "alice"], 0).on(alice_and_bob_saved),
    refuses(&["use", "carol"], 2, "store.not_found").on(alice_saved),
    gives(&["status"], 0).on(alice_saved),
    gives(&["status"], 0).on(the_token_is_revoked),
    refuses(&["status"], 1, "store.not_initialized"),
    refuses(&["status", "--daemon"], 1, "daemon.not_running"),
    refuses(&["daemon"], 1, "internal.error").on(a_file_in_the_socket_place),
    gives(&["config"], 0),
    gives(&["config", "switch_at"], 0),
    gives(&["config", "switch_at", "0.9"], 0),
    refuses(&["config", "no_such_key"], 2, "input.invalid"),
    refuses(&["config", "no_such_key", "1"], 2, "input.invalid"),
    refuses(&["config", "switch_at", "plenty"], 2, "input.invalid"),
    refuses(
        &["run", "claude-code/work", "--", "true"],
        6,
        "module.unsupported",
    ),
    refuses(&["run", "work", "--", "true"], 2, "input.invalid"),
    refuses(&["run", "other/work", "--", "true"], 2, "input.invalid"),
    refuses(&["run", "claude-code/work"], 2, "input.invalid"),
    gives(&["schema", "errors"], 0),
    refuses(&["schema", "nothing"], 2, "input.invalid"),
    refuses(&["migrate", "ccswitch"], 1, "migrate.no_source"),
    refuses(&["migrate"], 2, "input.invalid"),
];

/// `run` is unsupported for the one provider there is, `share` waits for the dev-mode store; `migrate` succeeds only with a
/// credential opened by `systemd-creds` (its own test is `tests/migrate.rs`); `daemon` runs until it is stopped, so
/// the table only meets it refusing (it is tested running in `src/daemon/tests`).
const ONLY_REFUSED: [&str; 4] = ["daemon", "run", "migrate", "share"];

fn catalog() -> ErrorCatalog {
    use agentctl_core::{crypto, daemon, keys, migrate, paths, provider, store};
    ErrorCatalog::core()
        .with(crypto::errors::ALL)
        .with(store::errors::ALL)
        .with(paths::errors::ALL)
        .with(keys::errors::ALL)
        .with(migrate::ERRORS)
        .with(provider::errors::ALL)
        .with(SERVICE_ERRORS)
        .with(daemon::errors::ALL)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn json_of(output: &Output) -> Value {
    assert_json_ok(output, ExitCode::Ok)
}

#[test]
fn every_row_exits_with_its_code_and_prints_one_document() {
    for row in TABLE {
        let world = World::new();
        (row.world)(&world);
        let output = world.agentctl(row.arguments);
        let told = format!("{:?}", row.arguments);
        assert_eq!(
            output.status.code(),
            Some(i32::from(row.code)),
            "{told}; stdout: {}; stderr: {}",
            text(&output.stdout),
            text(&output.stderr)
        );
        match row.answer {
            Answer::Data => {
                let code = ExitCode::try_from(row.code).expect("a code of the contract");
                assert_json_ok(&output, code);
            }
            Answer::Refused(id) => {
                assert_json_error(&output, &catalog(), id);
            }
        }
    }
}

#[test]
fn the_table_has_every_command_and_no_other() {
    let world = World::new();
    let output = world.agentctl(&["--help"]);
    let help = text(&output.stdout);
    let published: BTreeSet<String> = help
        .lines()
        .skip_while(|line| !line.starts_with("Commands:"))
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_string)
        .collect();
    let in_the_table: BTreeSet<String> = TABLE
        .iter()
        .map(|row| row.arguments[0].to_string())
        .collect();
    assert_eq!(in_the_table, published, "left: the table; right: the help");
}

#[test]
fn every_command_has_a_row_for_success_and_one_for_refusal() {
    let commands: BTreeSet<&str> = TABLE.iter().map(|row| row.arguments[0]).collect();
    for command in commands {
        let own: Vec<&Row> = TABLE
            .iter()
            .filter(|row| row.arguments[0] == command)
            .collect();
        assert!(
            own.iter().any(|row| row.code == 0) || ONLY_REFUSED.contains(&command),
            "`{command}` never succeeds in the table"
        );
        assert!(
            own.iter().any(|row| row.code != 0),
            "`{command}` never refuses in the table"
        );
    }
}

#[test]
fn a_missing_home_is_input_invalid() {
    let world = World::new();
    let output = world.agentctl_without_home(&["list"]);
    assert_json_error(&output, &catalog(), "input.invalid");
}

#[test]
fn the_error_schema_lists_the_ids_of_every_layer() {
    let world = World::new();
    let schema = json_of(&world.agentctl(&["schema", "errors"]));
    let ids: BTreeSet<&str> = schema["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap())
        .collect();
    for id in [
        "internal.error",
        "store.bad_key",
        "store.not_found",
        "paths.no_runtime_dir",
        "keys.locked",
        "migrate.no_source",
        "provider.not_signed_in",
        "service.locked",
        "service.no_session",
        "daemon.not_running",
        "daemon.already_running",
        "daemon.step_failed",
    ] {
        assert!(ids.contains(id), "{id} is missing from `schema errors`");
    }
}

#[test]
fn providers_name_claude_code_and_what_it_can_do() {
    let world = World::new();
    let document = json_of(&world.agentctl(&["providers"]));
    let provider = &document["providers"][0];
    assert_eq!(provider["id"], "claude-code");
    assert_eq!(provider["caps"]["activate_file"], true);
    assert_eq!(provider["caps"]["activate_env"], false);
}

#[test]
fn add_saves_the_login_and_reads_its_limits_from_the_server() {
    let world = World::new();
    signed_in(&world);
    let document = json_of(&world.agentctl(&["add", "alice"]));
    assert_eq!(document["active"], "alice");
    let account = &document["accounts"][0];
    assert_eq!(account["name"], "alice");
    assert_eq!(account["email"], "alice@example.com");
    let used: Vec<f64> = account["limits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|limit| limit["used"].as_f64().unwrap())
        .collect();
    assert_eq!(used, [0.25, 0.4]);
    let requests = world.server.requests();
    assert!(
        requests
            .iter()
            .any(|(path, token)| path == "/api/oauth/usage" && token == "Bearer sk-ant-oat-alice"),
        "the usage endpoint was not asked with the account's token: {requests:?}"
    );
    assert!(
        requests
            .iter()
            .any(|(path, _)| path == "/api/oauth/profile")
    );
}

#[test]
fn no_command_prints_a_token() {
    let world = World::new();
    alice_and_bob_saved(&world);
    for arguments in [
        &["status"][..],
        &["list"],
        &["use", "alice"],
        &["add", "bob"],
    ] {
        let output = world.agentctl(arguments);
        let shown = text(&output.stdout) + &text(&output.stderr);
        assert!(!shown.contains("sk-ant"), "`{arguments:?}` printed a token");
    }
}

#[test]
fn use_makes_the_account_the_live_login() {
    let world = World::new();
    alice_and_bob_saved(&world);
    assert_eq!(world.live_token(), "sk-ant-oat-bob");
    let document = json_of(&world.agentctl(&["use", "alice"]));
    assert_eq!(document["active"], "alice");
    assert_eq!(world.live_token(), "sk-ant-oat-alice");
}

#[test]
fn remove_takes_the_account_out_of_the_list() {
    let world = World::new();
    alice_and_bob_saved(&world);
    json_of(&world.agentctl(&["remove", "bob"]));
    let listed = json_of(&world.agentctl(&["list"]));
    let names: Vec<&str> = listed["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|account| account["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["alice"]);
}

#[test]
fn a_revoked_token_is_a_finding_in_the_status_not_a_failure() {
    let world = World::new();
    the_token_is_revoked(&world);
    let document = json_of(&world.agentctl(&["status"]));
    let reading = document["accounts"][0]["usageStatus"].as_str().unwrap();
    assert!(reading.contains("sign-in expired"), "got {reading:?}");
}

#[test]
fn a_changed_setting_stays_and_is_shown_back() {
    let world = World::new();
    let set = json_of(&world.agentctl(&["config", "switch_at", "0.9"]));
    assert_eq!(set["value"], 0.9);
    let shown = json_of(&world.agentctl(&["config", "switch_at"]));
    assert_eq!(shown["value"], 0.9);
    assert_eq!(
        json_of(&world.agentctl(&["config"]))["config"]["switch_at"],
        0.9
    );
}

#[test]
fn init_makes_a_store_the_other_commands_open() {
    let world = World::new();
    let created = json_of(&world.agentctl(&["init"]));
    assert_eq!(created["created"], true);
    assert_eq!(json_of(&world.agentctl(&["init"]))["created"], false);
    world.sign_in("alice");
    json_of(&world.agentctl(&["add", "alice"]));
}

#[test]
fn init_never_overwrites_a_key_that_does_not_verify() {
    let world = World::new();
    foreign_key(&world);
    let before = world.key_file();
    assert_eq!(world.agentctl(&["init"]).status.code(), Some(1));
    assert_eq!(world.key_file(), before);
}

#[test]
fn a_missing_store_says_how_to_start() {
    let world = World::new();
    let output = world.agentctl(&["status"]);
    let shown = text(&output.stdout);
    assert!(shown.contains("agentctl init") && shown.contains("migrate ccswitch"));
}
