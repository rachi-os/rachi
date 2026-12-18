//! `wm.toml`: the binds and the input of the session as data, the user's layer over the defaults.

use std::fs;

use rachi_config::{Action, Arg, Bind, Chord, Config, Layer, Wm};
use serde_json::json;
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

    fn with(text: &str) -> Self {
        let sandbox = Self::new();
        fs::create_dir_all(sandbox.directory.path().join("user")).unwrap();
        fs::write(sandbox.directory.path().join("user/wm.toml"), text).unwrap();
        sandbox
    }

    fn config(&self) -> Config {
        Config::at(
            self.directory.path().join("user"),
            self.directory.path().join("system"),
        )
    }

    fn written(&self) -> String {
        fs::read_to_string(self.directory.path().join("user/wm.toml")).unwrap_or_default()
    }
}

fn bind_of<'wm>(wm: &'wm Wm, chord: &str) -> Option<&'wm Bind> {
    let wanted = Chord::parse(chord).unwrap();
    wm.binds()
        .unwrap()
        .into_iter()
        .find(|(found, _)| *found == wanted)
        .map(|(_, bind)| bind)
}

#[test]
fn the_defaults_carry_the_binds_of_the_session() {
    let wm = Wm::default();
    let binds = wm.binds().unwrap();
    assert_eq!(binds.len(), 93);
    let terminal = bind_of(&wm, "Super+Return").unwrap();
    assert_eq!(terminal.command, ["alacritty"]);
    assert_eq!(terminal.title.as_deref(), Some("Open a terminal"));
    let lock = bind_of(&wm, "Super+Ctrl+L").unwrap();
    assert_eq!(lock.command, ["rachi", "lock"]);
    let close = bind_of(&wm, "Super+Q").unwrap();
    assert_eq!(close.action, Some(Action::WindowClose));
    assert!(!close.repeat);
    let tenth = bind_of(&wm, "Super+0").unwrap();
    assert_eq!(tenth.action, Some(Action::WorkspaceFocus));
    assert_eq!(tenth.arg, Some(Arg::Number(10)));
    let louder = bind_of(&wm, "XF86AudioRaiseVolume").unwrap();
    assert!(louder.locked);
    let wheel = bind_of(&wm, "Super+WheelDown").unwrap();
    assert_eq!(wheel.cooldown_ms, Some(150));
    let floating = bind_of(&wm, "Super+Alt+F").unwrap();
    assert_eq!(floating.command, ["rachi", "layout", "set", "floating"]);
    assert!(wm.input.touchpad.tap);
    assert!(wm.input.touchpad.natural_scroll);
}

#[test]
fn the_defaults_are_valid_and_every_default_chord_is_written_canonically() {
    let wm = Wm::default();
    wm.check().unwrap();
    for name in wm.bind.keys() {
        assert_eq!(&Chord::parse(name).unwrap().to_string(), name);
    }
}

#[test]
fn a_chord_is_the_same_in_any_order_of_its_modifiers() {
    let one = Chord::parse("Super+Shift+Ctrl+Left").unwrap();
    let other = Chord::parse("Ctrl+Super+Shift+Left").unwrap();
    assert_eq!(one, other);
    assert_eq!(one.to_string(), "Super+Ctrl+Shift+Left");
}

#[test]
fn a_chord_that_is_not_one_is_refused() {
    for wrong in [
        "",
        "Super+",
        "Super",
        "Mod+Return",
        "Super+Super+A",
        "Hyper+A",
        "Super+A+B",
        "Super+A.B",
        "Super+a b",
    ] {
        assert!(Chord::parse(wrong).is_err(), "{wrong:?} was taken");
    }
}

#[test]
fn a_bind_of_the_user_replaces_the_default_whole_in_any_spelling() {
    let sandbox = Sandbox::with("[bind.\"Return+Super\"]\naction = \"window.close\"\n");
    let error = sandbox.config().wm().unwrap_err();
    assert_eq!(error.id(), "config.invalid", "a key must end the chord");

    let sandbox = Sandbox::with(
        "[bind.\"Shift+Super+Ctrl+Left\"]\ncommand = [\"foot\"]\n\n[bind.\"Super+Return\"]\naction = \"window.close\"\n",
    );
    let wm = sandbox.config().wm().unwrap();
    assert_eq!(wm.binds().unwrap().len(), 93);
    let moved = bind_of(&wm, "Super+Ctrl+Shift+Left").unwrap();
    assert_eq!(moved.command, ["foot"]);
    assert_eq!(moved.action, None);
    let terminal = bind_of(&wm, "Super+Return").unwrap();
    assert_eq!(terminal.action, Some(Action::WindowClose));
    assert!(terminal.command.is_empty());
    assert_eq!(terminal.title, None, "nothing of the default is left");
}

#[test]
fn off_takes_a_default_bind_away_and_a_new_chord_adds_one() {
    let sandbox = Sandbox::with(
        "[bind.\"Super+Q\"]\noff = true\n\n[bind.\"Super+B\"]\ncommand = [\"firefox\"]\ntitle = \"Browser\"\n",
    );
    let wm = sandbox.config().wm().unwrap();
    assert!(bind_of(&wm, "Super+Q").is_none());
    assert_eq!(bind_of(&wm, "Super+B").unwrap().command, ["firefox"]);
    assert_eq!(wm.binds().unwrap().len(), 93);
    assert!(sandbox.config().validate().is_empty());
}

#[test]
fn a_bind_that_cannot_be_is_a_finding_of_validate() {
    for (text, expected) in [
        ("[bind.\"Super+B\"]\n", "an action or a command"),
        (
            "[bind.\"Super+B\"]\naction = \"window.close\"\ncommand = [\"foot\"]\n",
            "an action or a command",
        ),
        (
            "[bind.\"Super+B\"]\naction = \"window.explode\"\n",
            "window.explode",
        ),
        (
            "[bind.\"Super+B\"]\naction = \"workspace.focus\"\n",
            "a number",
        ),
        (
            "[bind.\"Super+B\"]\naction = \"workspace.focus\"\narg = 0\n",
            "a number",
        ),
        (
            "[bind.\"Super+B\"]\naction = \"window.width\"\narg = \"wide\"\n",
            "+10%",
        ),
        (
            "[bind.\"Super+B\"]\naction = \"window.close\"\narg = 3\n",
            "takes no arg",
        ),
        ("[bind.\"Mod+B\"]\ncommand = [\"foot\"]\n", "Super"),
        (
            "[bind.\"Super+Shift+B\"]\ncommand = [\"foot\"]\n\n[bind.\"Shift+Super+B\"]\ncommand = [\"kitty\"]\n",
            "twice",
        ),
        ("[bind.\"Super+B\"]\ncommand = [\"\"]\n", "program"),
    ] {
        let issues = Sandbox::with(text).config().validate();
        assert_eq!(issues.len(), 1, "{text}: {issues:?}");
        assert_eq!(issues[0].layer, Layer::User);
        assert_eq!(issues[0].file, "wm.toml");
        assert!(
            issues[0].message.contains(expected),
            "{text}: {} lacks {expected:?}",
            issues[0].message
        );
    }
}

#[test]
fn the_keys_of_the_file_are_read_and_set_like_any_other() {
    let sandbox = Sandbox::new();
    let config = sandbox.config();
    assert_eq!(
        config.get("wm.input.touchpad.tap").unwrap().value,
        json!(true)
    );
    assert_eq!(
        config.get("wm.bind.Super+Return.command").unwrap().value,
        json!(["alacritty"])
    );
    config.set("wm.gaps", "8", false).unwrap();
    config
        .set("wm.input.touchpad.natural_scroll", "false", false)
        .unwrap();
    let wm = config.wm().unwrap();
    assert_eq!(wm.gaps, Some(8));
    assert!(!wm.input.touchpad.natural_scroll);
    assert_eq!(wm.binds().unwrap().len(), 93);
    assert!(config.set("wm.gaps", "\"wide\"", false).is_err());
    assert!(config.set("wm.nonsense", "1", false).is_err());
    assert!(
        rachi_config::known_keys().contains(&"wm.gaps".to_owned()),
        "a key without a default is known all the same"
    );
}

#[test]
fn set_bind_writes_one_table_and_reset_bind_brings_the_default_back() {
    let sandbox = Sandbox::with("# mine\ngaps = 4\n");
    let config = sandbox.config();
    let bind = Bind {
        command: vec!["foot".into()],
        title: Some("Terminal".into()),
        ..Bind::default()
    };
    let would = config.set_bind("Shift+Super+Return", &bind, true).unwrap();
    assert!(would.dry_run);
    assert_eq!(sandbox.written(), "# mine\ngaps = 4\n");

    let applied = config.set_bind("Super+Return", &bind, false).unwrap();
    assert_eq!(applied.changes.len(), 1);
    assert_eq!(applied.changes[0].key, "wm.bind.Super+Return");
    assert_eq!(applied.changes[0].before["command"], json!(["alacritty"]));
    assert_eq!(applied.changes[0].after["command"], json!(["foot"]));
    assert!(sandbox.written().starts_with("# mine\ngaps = 4\n"));
    let wm = config.wm().unwrap();
    assert_eq!(bind_of(&wm, "Super+Return").unwrap().command, ["foot"]);

    let again = config.set_bind("Super+Return", &bind, false).unwrap();
    assert!(again.changes.is_empty());

    config.unset_bind("Super+Q", false).unwrap();
    assert!(bind_of(&config.wm().unwrap(), "Super+Q").is_none());

    let reset = config.reset_bind(Some("Return+Super"), false);
    assert!(reset.is_err(), "a chord ends with its key");
    let reset = config.reset_bind(Some("Super+Return"), false).unwrap();
    assert_eq!(reset.changes.len(), 1);
    let wm = config.wm().unwrap();
    assert_eq!(bind_of(&wm, "Super+Return").unwrap().command, ["alacritty"]);
    assert!(bind_of(&wm, "Super+Q").is_none());

    config.reset_bind(None, false).unwrap();
    assert_eq!(sandbox.written(), "# mine\ngaps = 4\n");
    assert!(bind_of(&config.wm().unwrap(), "Super+Q").is_some());
}

#[test]
fn set_bind_refuses_what_validate_would_find_and_writes_nothing() {
    let sandbox = Sandbox::new();
    let config = sandbox.config();
    let nothing = Bind::default();
    let error = config.set_bind("Super+B", &nothing, false).unwrap_err();
    assert_eq!(error.id(), "input.invalid");
    let wrong = config
        .set_bind(
            "Mod+B",
            &Bind {
                command: vec!["foot".into()],
                ..Bind::default()
            },
            false,
        )
        .unwrap_err();
    assert_eq!(wrong.id(), "input.invalid");
    assert_eq!(sandbox.written(), "");
}

#[test]
fn a_set_bind_in_another_spelling_replaces_the_one_the_user_wrote() {
    let sandbox = Sandbox::with("[bind.\"Shift+Super+B\"]\ncommand = [\"kitty\"]\n");
    let config = sandbox.config();
    let bind = Bind {
        command: vec!["foot".into()],
        ..Bind::default()
    };
    config.set_bind("Super+Shift+B", &bind, false).unwrap();
    assert!(!sandbox.written().contains("kitty"));
    assert!(config.validate().is_empty());
    assert_eq!(
        bind_of(&config.wm().unwrap(), "Super+Shift+B")
            .unwrap()
            .command,
        ["foot"]
    );
}
