//! `rachi doctor` through the binary, on a system in a temporary directory.

mod common;

use std::fs;
use std::process::Command;

use common::{ROOT_UID, Sandbox, USER_UID, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::{Value, json};

fn ids(report: &Value, list: &str) -> Vec<String> {
    report[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["id"].as_str().unwrap().to_owned())
        .collect()
}

fn begin(sandbox: &Sandbox) -> String {
    let begun = assert_json_ok(&sandbox.rachi(&["tx", "begin"]), ExitCode::Ok);
    begun["transaction"]["id"].as_str().unwrap().to_owned()
}

/// A commit that took its post snapshot and lost power before it removed
/// the state file.
fn leave_a_commit_unfinished(sandbox: &Sandbox) -> String {
    let id = begin(sandbox);
    let state = fs::read(sandbox.state_file()).unwrap();
    assert_json_ok(&sandbox.rachi(&["tx", "commit"]), ExitCode::Ok);
    fs::write(sandbox.state_file(), state).unwrap();
    id
}

#[test]
fn a_clean_system_is_exit_code_0_without_findings_and_needs_no_root() {
    let sandbox = Sandbox::new();
    let before = sandbox.files();
    let report = assert_json_ok(&sandbox.rachi_as(USER_UID, &["doctor"]), ExitCode::Ok);
    assert_eq!(report["schema"], 1);
    assert_eq!(report["findings"], json!([]));
    assert_eq!(report["fixed"], json!([]));
    assert_eq!(
        report["summary"],
        json!({"critical": 0, "warning": 0, "info": 0})
    );
    assert_eq!(sandbox.files(), before);
}

#[test]
fn a_transaction_left_open_by_another_boot_is_exit_code_4_and_fix_does_not_decide_it() {
    let sandbox = Sandbox::new();
    let open = begin(&sandbox);
    sandbox.reboot();
    let before = sandbox.files();
    for arguments in [&["doctor"][..], &["doctor", "--fix"]] {
        let report = assert_json_ok(&sandbox.rachi(arguments), ExitCode::ProblemsFound);
        assert_eq!(ids(&report, "findings"), ["tx.open_stale"]);
        assert_eq!(report["findings"][0]["severity"], "critical");
        assert!(
            report["findings"][0]["evidence"]
                .as_str()
                .unwrap()
                .contains(&open)
        );
        assert_eq!(report["fixed"], json!([]));
        assert_eq!(report["summary"]["critical"], 1);
    }
    assert_eq!(sandbox.files(), before);
}

#[test]
fn fix_completes_an_unfinished_commit() {
    let sandbox = Sandbox::new();
    let id = leave_a_commit_unfinished(&sandbox);
    let before = sandbox.files();

    let found = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::ProblemsFound);
    assert_eq!(ids(&found, "findings"), ["tx.commit_unfinished"]);
    assert_eq!(found["findings"][0]["severity"], "warning");
    assert_eq!(found["findings"][0]["fix"]["auto"], true);
    let planned = assert_json_ok(
        &sandbox.rachi(&["doctor", "--fix", "--dry-run"]),
        ExitCode::ProblemsFound,
    );
    assert_eq!(planned, found);
    assert_eq!(sandbox.files(), before);

    let fixed = assert_json_ok(&sandbox.rachi(&["doctor", "--fix"]), ExitCode::Ok);
    assert_eq!(ids(&fixed, "fixed"), ["tx.commit_unfinished"]);
    assert_eq!(fixed["findings"], json!([]));
    assert!(!sandbox.state_file().exists());
    let listed = assert_json_ok(&sandbox.rachi(&["tx", "list"]), ExitCode::Ok);
    assert_eq!(listed["transactions"][0]["id"], id.as_str());
    assert_eq!(listed["transactions"][0]["state"], "committed");

    let clean = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::Ok);
    assert_eq!(clean["findings"], json!([]));
}

#[test]
fn fix_without_root_is_code_3_and_repairs_nothing() {
    let sandbox = Sandbox::new();
    leave_a_commit_unfinished(&sandbox);
    let before = sandbox.files();
    let refusal = assert_json_error(
        &sandbox.rachi_as(USER_UID, &["doctor", "--fix"]),
        &catalog(),
        "auth.required",
    );
    assert_eq!(refusal.error.code.as_u8(), 3);
    assert_eq!(sandbox.files(), before);
    let planned = assert_json_ok(
        &sandbox.rachi_as(USER_UID, &["doctor", "--fix", "--dry-run"]),
        ExitCode::ProblemsFound,
    );
    assert_eq!(ids(&planned, "findings"), ["tx.commit_unfinished"]);
}

#[test]
fn fix_settles_an_interrupted_rollback() {
    let sandbox = Sandbox::new();
    sandbox.put(
        "sandbox/snapshots.json",
        r#"{"trees": [["root", []]], "snapshots": [], "created": 0, "rollback_interrupted": true}"#,
    );
    let found = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::ProblemsFound);
    assert_eq!(ids(&found, "findings"), ["rollback.interrupted"]);
    assert_eq!(found["findings"][0]["severity"], "critical");

    let fixed = assert_json_ok(&sandbox.rachi(&["doctor", "--fix"]), ExitCode::Ok);
    assert_eq!(ids(&fixed, "fixed"), ["rollback.interrupted"]);
    assert_eq!(fixed["findings"], json!([]));
}

#[test]
fn a_check_that_cannot_look_is_a_warning_and_the_worst_finding_comes_first() {
    let sandbox = Sandbox::new();
    fs::remove_file(sandbox.root().join("sandbox/replies/journalctl")).unwrap();
    sandbox.reply(
        "systemctl",
        r#"[{"unit":"example.service","load":"loaded","active":"failed","sub":"failed","description":"Example"}]"#,
    );
    let report = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::ProblemsFound);
    assert_eq!(
        ids(&report, "findings"),
        ["units.failed", "doctor.check_failed"]
    );
    assert_eq!(
        report["summary"],
        json!({"critical": 1, "warning": 1, "info": 0})
    );
}

#[test]
fn an_info_finding_alone_is_exit_code_0() {
    let sandbox = Sandbox::new();
    begin(&sandbox);
    assert_json_ok(&sandbox.rachi(&["tx", "rollback"]), ExitCode::Ok);
    let report = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::Ok);
    assert_eq!(ids(&report, "findings"), ["tx.orphan_snapshot"]);
    assert_eq!(report["summary"]["info"], 1);
}

#[test]
fn the_report_is_the_same_under_any_locale_and_text_without_json() {
    let sandbox = Sandbox::new();
    begin(&sandbox);
    sandbox.reboot();
    let plain = sandbox.rachi(&["doctor"]);
    let russian = sandbox
        .command(ROOT_UID, &["doctor", "--json"])
        .env("LANG", "ru_RU.UTF-8")
        .env("LC_ALL", "ru_RU.UTF-8")
        .env("LANGUAGE", "ru")
        .output()
        .unwrap();
    assert_eq!(plain.stdout, russian.stdout);
    assert_eq!(plain.status, russian.status);

    let text = sandbox.rachi_plain(&["doctor"]);
    assert_eq!(text.status.code(), Some(4));
    let printed = String::from_utf8_lossy(&text.stdout);
    assert!(
        printed.starts_with("critical  tx.open_stale  "),
        "{printed}"
    );
    assert!(
        printed.ends_with("1 critical, 0 warnings, 0 info\n"),
        "{printed}"
    );
}

#[test]
fn a_temporary_root_without_the_sandbox_is_refused_before_anything_runs() {
    let sandbox = Sandbox::new();
    let before = sandbox.files();
    for arguments in [&["doctor"][..], &["doctor", "--fix"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_rachi"))
            .args(arguments)
            .arg("--json")
            .arg("--root")
            .arg(sandbox.root())
            .output()
            .unwrap();
        let refusal = assert_json_error(&output, &catalog(), "input.invalid");
        assert_eq!(refusal.error.code.as_u8(), 2);
    }
    assert_eq!(sandbox.files(), before);
}

#[test]
fn schema_doctor_snapshot() {
    let sandbox = Sandbox::new();
    let schema = assert_json_ok(&sandbox.rachi(&["schema", "doctor"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_doctor", schema);
}

#[test]
fn a_section_of_a_disabled_module_is_exit_code_4() {
    let sandbox = Sandbox::new();
    sandbox.put_in_home(
        ".config/rachi/packages.toml",
        "[flatpak]\npackages = [\"org.example.App\"]\n",
    );
    let before = sandbox.files();
    let report = assert_json_ok(
        &sandbox.rachi_as(USER_UID, &["doctor"]),
        ExitCode::ProblemsFound,
    );
    assert_eq!(ids(&report, "findings"), ["pkg.module_disabled_section"]);
    assert_eq!(
        report["summary"],
        json!({"critical": 0, "warning": 1, "info": 0})
    );
    insta::assert_json_snapshot!(report);
    assert_eq!(sandbox.files(), before);
}

#[test]
fn a_manifest_that_cannot_be_read_is_critical() {
    let sandbox = Sandbox::new();
    sandbox.put_in_home(".config/rachi/packages.toml", "[flatpak\n");
    let report = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::ProblemsFound);
    assert_eq!(ids(&report, "findings"), ["pkg.manifest_invalid"]);
    assert_eq!(report["findings"][0]["severity"], "critical");
}

#[test]
fn a_package_database_with_a_left_lock_and_no_hook_is_a_warning_and_an_info() {
    let sandbox = Sandbox::new();
    sandbox.put("var/lib/pacman/db.lck", "");
    sandbox.reply("pgrep", "");
    sandbox.reply("pacman", "No database errors have been found!\n");
    let report = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::ProblemsFound);
    assert_eq!(
        ids(&report, "findings"),
        ["pkg.db_locked", "pkg.guard_hook_missing"]
    );
    assert_eq!(
        report["summary"],
        json!({"critical": 0, "warning": 1, "info": 1})
    );
}

#[test]
fn a_package_database_with_its_guard_in_place_is_clean() {
    let sandbox = Sandbox::new();
    sandbox.put("var/lib/pacman/local/.keep", "");
    sandbox.put("usr/share/libalpm/hooks/00-rachi-guard.hook", "");
    sandbox.put("usr/share/rachi/hooks/pacman-guard", "");
    sandbox.reply("pgrep", "");
    sandbox.reply("pacman", "");
    let report = assert_json_ok(&sandbox.rachi_as(USER_UID, &["doctor"]), ExitCode::Ok);
    assert_eq!(report["findings"], json!([]));
}

#[test]
fn a_wm_module_of_another_contract_is_a_warning_in_the_report() {
    let sandbox = Sandbox::new();
    let system = rachi_paths::SystemPaths::new("/");
    let relative = |path: std::path::PathBuf| path.strip_prefix("/").unwrap().display().to_string();
    sandbox.put(
        &relative(system.modules_config()),
        "schema = 1\nenabled = [\"wm.niri\"]\n",
    );
    sandbox.put(
        &relative(system.modules_dir().join("wm/niri.toml")),
        "id = \"niri\"\nkind = \"wm\"\ncontract = 99\ncaps = []\n",
    );
    sandbox.put("var/lib/pacman/local/.keep", "");
    sandbox.put("usr/share/libalpm/hooks/00-rachi-guard.hook", "");
    sandbox.put("usr/share/rachi/hooks/pacman-guard", "");
    sandbox.reply("pgrep", "");
    sandbox.reply("pacman", "");
    let report = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::ProblemsFound);
    assert_eq!(ids(&report, "findings"), ["wm.contract_mismatch"]);
}

#[test]
fn doctor_never_shows_a_token_of_the_environment() {
    const FAKE_TOKEN: &str = "test-token-not-real";
    let sandbox = Sandbox::new();
    let mut command = sandbox.command(USER_UID, &["doctor", "--json"]);
    let output = command
        .env("GH_TOKEN", FAKE_TOKEN)
        .env("GITHUB_TOKEN", FAKE_TOKEN)
        .output()
        .unwrap();
    for shown in [&output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(shown).contains(FAKE_TOKEN));
    }
}

const TOKENS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/tokens");
const USER_THEME: &str = ".config/rachi/shell/Theme.json";
const LANGUAGE_FILE: &str = ".config/rachi/locale.toml";

fn copy(from: &std::path::Path, to: &std::path::Path) {
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::create_dir_all(to).unwrap();
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// What the shell package ships: the base theme of both schemes and catalogs. Returns the dark base.
fn ship_the_shell(sandbox: &Sandbox) -> Value {
    let theme_dir = sandbox.root().join("usr/share/rachi/theme");
    let out = theme_dir.display().to_string();
    assert_json_ok(
        &sandbox.rachi(&["theme", "build", "--tokens", TOKENS, "--out", &out]),
        ExitCode::Ok,
    );
    copy(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/i18n"),
        &sandbox.root().join("usr/share/rachi/i18n"),
    );
    serde_json::from_str(&fs::read_to_string(theme_dir.join("Theme-dark.json")).unwrap()).unwrap()
}

fn evidence_of(report: &Value, id: &str) -> Vec<String> {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["id"] == id)
        .map(|finding| {
            assert_eq!(finding["severity"], "warning", "{finding}");
            finding["evidence"].as_str().unwrap().to_owned()
        })
        .collect()
}

#[test]
fn a_healthy_shell_has_no_finding_and_is_only_read() {
    let sandbox = Sandbox::new();
    let theme = ship_the_shell(&sandbox);
    sandbox.put_in_home(USER_THEME, &theme.to_string());
    sandbox.put_in_home(LANGUAGE_FILE, "# chosen\nlanguage = \"ru\"\n");
    let before = sandbox.files();
    let report = assert_json_ok(&sandbox.rachi_as(USER_UID, &["doctor"]), ExitCode::Ok);
    assert_eq!(report["findings"], json!([]));
    assert_eq!(sandbox.files(), before);
}

#[test]
fn a_refused_theme_is_a_warning_that_names_the_file_and_the_key() {
    let sandbox = Sandbox::new();
    let mut theme = ship_the_shell(&sandbox);
    theme["component"]["barPanel"]["height"]
        .as_object_mut()
        .unwrap()
        .remove("m");
    sandbox.put_in_home(USER_THEME, &theme.to_string());
    let report = assert_json_ok(
        &sandbox.rachi_as(USER_UID, &["doctor"]),
        ExitCode::ProblemsFound,
    );
    assert_eq!(ids(&report, "findings"), ["theme.refused"]);
    let evidence = evidence_of(&report, "theme.refused");
    let file = sandbox.home().join(USER_THEME).display().to_string();
    assert!(
        evidence[0].contains(&file) && evidence[0].contains("component.barPanel.height.m"),
        "{evidence:?}"
    );
    assert_eq!(report["summary"]["critical"], 0);

    // Not even JSON: still the file, and no key to name.
    sandbox.put_in_home(USER_THEME, "{");
    let report = assert_json_ok(
        &sandbox.rachi_as(USER_UID, &["doctor"]),
        ExitCode::ProblemsFound,
    );
    assert!(evidence_of(&report, "theme.refused")[0].contains(&file));
}

#[test]
fn catalogs_and_a_language_file_that_do_not_read_are_warnings_that_name_the_file_and_the_id() {
    let sandbox = Sandbox::new();
    ship_the_shell(&sandbox);
    let catalog_file = sandbox.root().join("usr/share/rachi/i18n/ru/probe.ftl");
    let text = fs::read_to_string(&catalog_file).unwrap();
    fs::write(
        &catalog_file,
        text.replace("Привет, { $name }", "Привет, { NUMBER($name) }"),
    )
    .unwrap();
    sandbox.put_in_home(LANGUAGE_FILE, "language = \"C\"\n");
    let report = assert_json_ok(
        &sandbox.rachi_as(USER_UID, &["doctor"]),
        ExitCode::ProblemsFound,
    );
    assert_eq!(
        ids(&report, "findings"),
        ["i18n.catalog_unreadable", "i18n.language_file_unreadable"]
    );
    let catalogs = evidence_of(&report, "i18n.catalog_unreadable");
    assert!(
        catalogs[0].contains(&catalog_file.display().to_string())
            && catalogs[0].contains("greeting"),
        "{catalogs:?}"
    );
    let language = evidence_of(&report, "i18n.language_file_unreadable");
    assert!(
        language[0].contains(&sandbox.home().join(LANGUAGE_FILE).display().to_string())
            && language[0].contains("language"),
        "{language:?}"
    );
    assert_eq!(report["summary"]["critical"], 0);
}

const BAR_FILE: &str = ".config/rachi/bar.toml";

#[test]
fn an_edit_of_the_bar_the_shell_does_not_draw_is_a_warning_that_names_the_file_and_the_edit() {
    let sandbox = Sandbox::new();
    let theme = ship_the_shell(&sandbox);
    sandbox.put_in_home(USER_THEME, &theme.to_string());
    sandbox.put_in_home(
        BAR_FILE,
        r#"inset = 4
edits = [{ op = "remove", id = "clock" }, { op = "add", id = "tray", lane = "end" }]

[monitor."DP-1"]
edits = [{ op = "add", id = "clock", lane = "end" }]
"#,
    );
    let report = assert_json_ok(
        &sandbox.rachi_as(USER_UID, &["doctor"]),
        ExitCode::ProblemsFound,
    );
    assert_eq!(
        ids(&report, "findings"),
        ["bar.edit_ignored", "bar.edit_ignored"]
    );
    let evidence = evidence_of(&report, "bar.edit_ignored");
    let file = sandbox.home().join(BAR_FILE).display().to_string();
    assert!(
        evidence[0].contains(&file) && evidence[0].contains("`bar.edits[1]`"),
        "{evidence:?}"
    );
    assert!(evidence[0].contains("`tray`"), "{evidence:?}");
    assert!(
        evidence[1].contains("`bar.monitor.DP-1.edits[0]`") && evidence[1].contains("`clock`"),
        "{evidence:?}"
    );
}

#[test]
fn a_bar_the_shell_draws_as_written_has_no_finding() {
    let sandbox = Sandbox::new();
    let theme = ship_the_shell(&sandbox);
    sandbox.put_in_home(USER_THEME, &theme.to_string());
    sandbox.put_in_home(
        BAR_FILE,
        "preset = \"fixed\"\ninset = 4\nedits = [{ op = \"remove\", id = \"clock\" }]\n",
    );
    let report = assert_json_ok(&sandbox.rachi_as(USER_UID, &["doctor"]), ExitCode::Ok);
    assert_eq!(report["findings"], json!([]));
}

#[test]
fn a_system_without_the_shell_has_no_finding_of_it() {
    let sandbox = Sandbox::new();
    sandbox.put_in_home(BAR_FILE, "edits = [{ op = \"remove\", id = \"sound\" }]\n");
    sandbox.put_in_home(USER_THEME, "{");
    sandbox.put_in_home(LANGUAGE_FILE, "language = ");
    let report = assert_json_ok(&sandbox.rachi_as(USER_UID, &["doctor"]), ExitCode::Ok);
    assert_eq!(report["findings"], json!([]));
}
