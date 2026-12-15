//! `rachi ui` through the binary, with the user's layer and the system in a temporary directory.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_ok;
use serde_json::{Value, json};
use tempfile::TempDir;

struct Sandbox {
    directory: TempDir,
}

impl Sandbox {
    fn new() -> Self {
        Self {
            directory: TempDir::new().unwrap(),
        }
    }

    fn root(&self) -> PathBuf {
        self.directory.path().join("root")
    }

    fn user_file(&self) -> PathBuf {
        self.directory.path().join("home/.config/rachi/ui.toml")
    }

    fn put_in_root(&self, relative: &str, text: &str) {
        let file = self.root().join(relative);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn rachi_with(&self, arguments: &[&str], renderer: Option<&str>) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
        command
            .args(arguments)
            .arg("--json")
            .arg("--root")
            .arg(self.root())
            .env("HOME", self.directory.path().join("home"))
            .env(
                "XDG_CONFIG_HOME",
                self.directory.path().join("home/.config"),
            )
            .env_remove("LIBGL_ALWAYS_SOFTWARE")
            .env_remove("GL_RENDERER")
            .env("LANG", "C")
            .env("LC_ALL", "C");
        if let Some(renderer) = renderer {
            command.env("GL_RENDERER", renderer);
        }
        command.output().expect("rachi starts")
    }

    fn data(&self, arguments: &[&str]) -> Value {
        assert_json_ok(&self.rachi_with(arguments, None), ExitCode::Ok)
    }
}

#[test]
fn effects_reads_the_default_and_says_what_auto_comes_to() {
    let sandbox = Sandbox::new();
    let data = sandbox.data(&["ui", "effects"]);
    assert_eq!(data["key"], "ui.effects");
    assert_eq!(data["value"], "auto");
    assert_eq!(data["layer"], "default");
    assert_eq!(data["changed"], false);
    assert_eq!(
        data["effective"],
        json!({"level": "reduced", "reason": "no_blur_layer"}),
        "no compositor module in the sandbox, so no blur.layer cap"
    );
}

#[test]
fn auto_reads_the_renderer_and_the_power_state_of_the_machine() {
    let sandbox = Sandbox::new();
    let software = assert_json_ok(
        &sandbox.rachi_with(&["ui", "effects"], Some("llvmpipe (LLVM 19)")),
        ExitCode::Ok,
    );
    assert_eq!(
        software["effective"],
        json!({"level": "none", "reason": "software_renderer"})
    );

    sandbox.put_in_root("sys/class/power_supply/BAT0/type", "Battery\n");
    sandbox.put_in_root("sys/class/power_supply/BAT0/status", "Discharging\n");
    sandbox.put_in_root("sys/firmware/acpi/platform_profile", "low-power\n");
    let saver = sandbox.data(&["ui", "effects"]);
    assert_eq!(
        saver["effective"],
        json!({"level": "reduced", "reason": "power_saver"})
    );
}

#[test]
fn a_named_level_is_explicit() {
    let sandbox = Sandbox::new();
    let data = sandbox.data(&["ui", "effects", "--set", "full"]);
    assert_eq!(data["value"], "full");
    assert_eq!(data["previous"], "auto");
    assert_eq!(data["changed"], true);
    assert_eq!(data["layer"], "user");
    assert_eq!(
        data["effective"],
        json!({"level": "full", "reason": "explicit"})
    );
    assert_eq!(
        fs::read_to_string(sandbox.user_file()).unwrap(),
        "effects = \"full\"\n"
    );
}

#[test]
fn dry_run_writes_nothing_and_a_repeat_changes_nothing() {
    let sandbox = Sandbox::new();
    let planned = sandbox.data(&["ui", "tempo", "--set", "calm", "--dry-run"]);
    assert_eq!(planned["value"], "calm");
    assert_eq!(planned["previous"], "standard");
    assert_eq!(planned["dry_run"], true);
    assert_eq!(planned["changed"], true);
    assert!(!sandbox.user_file().exists());

    sandbox.data(&["ui", "tempo", "--set", "calm"]);
    let again = sandbox.data(&["ui", "tempo", "--set", "calm"]);
    assert_eq!(again["changed"], false);
    assert_eq!(sandbox.data(&["ui", "tempo"])["value"], "calm");
}

#[test]
fn theme_transition_is_set_and_read() {
    let sandbox = Sandbox::new();
    assert_eq!(
        sandbox.data(&["ui", "theme-transition"])["value"],
        "crossfade"
    );
    sandbox.data(&["ui", "theme-transition", "--set", "wipe"]);
    let data = sandbox.data(&["ui", "theme-transition"]);
    assert_eq!(data["value"], "wipe");
    assert_eq!(data["key"], "ui.theme_transition");
}

#[test]
fn a_value_nobody_knows_is_refused_and_writes_nothing() {
    let sandbox = Sandbox::new();
    for arguments in [
        ["ui", "effects", "--set", "loud"],
        ["ui", "tempo", "--set", "fast"],
        ["ui", "theme-transition", "--set", "spin"],
    ] {
        let output = sandbox.rachi_with(&arguments, None);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
    }
    assert!(!sandbox.user_file().exists());
}

#[test]
fn the_ui_file_is_one_of_the_files_of_rachi_config() {
    let sandbox = Sandbox::new();
    sandbox.data(&["ui", "tempo", "--set", "quick"]);
    let entry = sandbox.data(&["config", "get", "ui.tempo"]);
    assert_eq!(entry["value"], "quick");
    let schema = assert_json_ok(&sandbox.rachi_with(&["schema", "ui"], None), ExitCode::Ok);
    assert!(schema["file"]["properties"]["tempo"].is_object());
}
