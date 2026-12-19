//! The contract of exit codes: every subcommand, every code it can give, and
//! one `error` object whenever it refuses.
//!
//! The subcommands are read from the binary's own help, so one added later
//! has no row here and fails `the_table_has_every_subcommand_and_no_other`.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, Output};

use common::daemon::World;
use common::layout::World as LayoutWorld;
use common::lock::World as LockWorld;
use common::notify::World as NotifyWorld;
use common::notify_bus::World as NotifyBusWorld;
use common::server::{Reply, Server};
use common::wm::World as WmWorld;
use common::{ROOT_UID, Sandbox, USER_UID, catalog, clone_of_fixture};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};

#[derive(Clone, Copy)]
enum Answer {
    /// The command's own document: it worked, with or without findings.
    Data,
    /// The envelope with this error id.
    Refused(&'static str),
}

#[derive(Clone, Copy)]
struct Row {
    command: &'static str,
    code: u8,
    answer: Answer,
    arguments: &'static [&'static str],
    uid: &'static str,
    system: fn(&Sandbox),
    home_known: bool,
    packages: fn(&World),
    window_actions: bool,
    daemon: bool,
    clone: fn(&Path),
}

impl Row {
    const fn with(mut self, arguments: &'static [&'static str]) -> Self {
        self.arguments = arguments;
        self
    }

    const fn on(mut self, system: fn(&Sandbox)) -> Self {
        self.system = system;
        self
    }

    /// What the backends and the manifest of a `pkg` command are like.
    const fn with_packages(mut self, packages: fn(&World)) -> Self {
        self.packages = packages;
        self
    }

    /// The layout daemon serves a compositor that claims no capability.
    const fn on_a_bare_compositor(mut self) -> Self {
        self.window_actions = false;
        self
    }

    /// No `rachi-wmd` runs in the session.
    const fn without_daemon(mut self) -> Self {
        self.daemon = false;
        self
    }

    /// What the clone of a `wallpaper` command is like, from the fixture repository.
    const fn on_clone(mut self, clone: fn(&Path)) -> Self {
        self.clone = clone;
        self
    }

    fn run_on_a_clone(&self, arguments: &[&str]) -> Output {
        let (guard, clone) = clone_of_fixture();
        (self.clone)(&clone);
        let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
        command.args(arguments).arg("--clone").arg(&clone);
        for variable in [
            "RACHI_GITHUB_API",
            "RACHI_WALLHAVEN_API",
            "RACHI_PEXELS_API",
            "RACHI_ZASTAVOK_BASE",
        ] {
            command.env(variable, an_address_nobody_listens_on());
        }
        for variable in ["PEXELS_API_KEY", "GH_TOKEN", "GITHUB_TOKEN"] {
            command.env_remove(variable);
        }
        command
            .env("RACHI_NO_KEYRING", "1")
            .env("PATH", guard.path());
        command.arg("--json").output().expect("rachi starts")
    }

    /// `repo add|remove|sync` on the sandbox home: the GitHub is a closed local port, no keyring, no program on the `PATH`.
    fn run_repo_edit(&self, sandbox: &Sandbox, arguments: &[&str]) -> Output {
        let no_programs = tempfile::tempdir().expect("an empty folder");
        let github = arguments
            .contains(&"--dry-run")
            .then(a_github_with_an_empty_set);
        sandbox
            .command(self.uid, arguments)
            .env(
                "RACHI_GITHUB_API",
                github
                    .as_ref()
                    .map_or_else(an_address_nobody_listens_on, |server| server.url("")),
            )
            .env("RACHI_NO_KEYRING", "1")
            .env("PATH", no_programs.path())
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN")
            .arg("--json")
            .output()
            .expect("rachi starts")
    }

    const fn as_user(mut self) -> Self {
        self.uid = USER_UID;
        self
    }

    const fn without_home(mut self) -> Self {
        self.home_known = false;
        self
    }

    fn run(&self, sandbox: &Sandbox) -> Output {
        let mut arguments: Vec<&str> = self.command.split(' ').collect();
        arguments.extend(self.arguments);
        if arguments[0] == "pkg" {
            let world = World::new();
            (self.packages)(&world);
            return world.rachi(&arguments[1..]);
        }
        if arguments.starts_with(&["wallpaper", "repo", "list"]) {
            return sandbox.rachi(&arguments);
        }
        if arguments.starts_with(&["wallpaper", "repo", "add"])
            || arguments.starts_with(&["wallpaper", "repo", "copy"])
            || arguments.starts_with(&["wallpaper", "repo", "new"])
            || arguments.starts_with(&["wallpaper", "repo", "remove"])
            || arguments.starts_with(&["wallpaper", "repo", "sync"])
            || arguments.starts_with(&["wallpaper", "repo", "verify", "public"])
        {
            return self.run_repo_edit(sandbox, &arguments);
        }
        if arguments[0] == "wallpaper" {
            return self.run_on_a_clone(&arguments);
        }
        if arguments[0] == "layout" {
            let world = if self.window_actions {
                LayoutWorld::new()
            } else {
                LayoutWorld::bare()
            };
            return world.rachi(&arguments[1..]);
        }
        if arguments[0] == "lock" {
            let mut with_json = arguments[1..].to_vec();
            with_json.push("--json");
            return LockWorld::new().rachi(&with_json);
        }
        if arguments.starts_with(&["notify", "send"]) {
            let world = if self.daemon {
                NotifyBusWorld::with_capabilities(&["actions", "body"])
            } else {
                NotifyBusWorld::without_server()
            };
            return world.rachi(&arguments[2..]);
        }
        if arguments[0] == "notify" {
            let world = if self.daemon {
                NotifyWorld::new()
            } else {
                NotifyWorld::without_daemon()
            };
            return world.rachi(&arguments[1..]);
        }
        if arguments[0] == "summon" {
            let world = if self.daemon {
                WmWorld::new()
            } else {
                WmWorld::without_daemon()
            };
            world.put_entry(
                "org.example.Files",
                "[Desktop Entry]\nName=Files\nExec=files %U\n",
            );
            return world.run(&arguments);
        }
        if arguments.starts_with(&["wm", "state"]) {
            let world = if self.daemon {
                WmWorld::new()
            } else {
                WmWorld::without_daemon()
            };
            return world.rachi(&arguments[1..]);
        }
        if arguments.starts_with(&["plugin", "loads"]) && matches!(self.answer, Answer::Data) {
            let runtime = tempfile::tempdir().expect("a runtime directory");
            let mut command = sandbox.command(self.uid, &arguments);
            command.env("XDG_RUNTIME_DIR", runtime.path());
            return command.arg("--json").output().expect("rachi starts");
        }
        let resolved: Vec<String> = arguments
            .iter()
            .map(|argument| sandbox.resolve(argument))
            .collect();
        let resolved: Vec<&str> = resolved.iter().map(String::as_str).collect();
        let mut command = sandbox.command(self.uid, &resolved);
        if !self.home_known {
            command.env_remove("HOME").env_remove("XDG_CONFIG_HOME");
        }
        command.arg("--json").output().expect("rachi starts")
    }
}

/// A GitHub whose repository holds one empty set `set-2026.12`, for the dry runs that must read before they plan.
fn a_github_with_an_empty_set() -> Server {
    let address = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let own = address.clone();
    let server = Server::start(Box::new(move |line| {
        let base = "/repos/rachi-os/rachi-wallpapers/releases";
        let path = line.strip_prefix("GET ").unwrap_or_default();
        if path == format!("{base}/tags/set-2026.12") {
            return Reply::ok(r#"{"id":1}"#);
        }
        if path == format!("{base}/1/assets?per_page=100&page=1") {
            let url = own.lock().expect("address").clone();
            return Reply::ok(format!(
                r#"[{{"name":"catalog.json","size":14,"browser_download_url":"{url}/files/catalog.json"}}]"#
            ));
        }
        if path == "/files/catalog.json" {
            return Reply::ok(r#"{"images":[]}"#);
        }
        Reply::status("404 Not Found")
    }));
    *address.lock().expect("address") = server.url("");
    server
}

/// The GitHub of the tests: a local port that was free a moment ago, so a network check ends `net.unavailable`.
fn an_address_nobody_listens_on() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    format!("http://{}", listener.local_addr().expect("its address"))
}

const fn row(command: &'static str, code: u8, answer: Answer) -> Row {
    Row {
        command,
        code,
        answer,
        arguments: &[],
        uid: ROOT_UID,
        system: untouched,
        home_known: true,
        packages: |_| {},
        window_actions: true,
        daemon: true,
        clone: |_| {},
    }
}

const fn gives(command: &'static str, code: u8) -> Row {
    row(command, code, Answer::Data)
}

const fn refuses(command: &'static str, code: u8, id: &'static str) -> Row {
    row(command, code, Answer::Refused(id))
}

fn untouched(_sandbox: &Sandbox) {}

/// The fixture repository keeps its one open entry: nothing for `verify --licences` to find.
fn a_repos_file_without_a_url(sandbox: &Sandbox) {
    sandbox.put_in_home(
        ".config/rachi/wallpapers/repos.toml",
        "[[repo]]\nid = \"mine\"\n",
    );
}

/// Nothing followed is enabled: `repo sync` has nothing to read.
fn no_repository_enabled(sandbox: &Sandbox) {
    sandbox.put_in_home(
        ".config/rachi/wallpapers/repos.toml",
        "[[repo]]\nid = \"public\"\nenabled = false\n",
    );
}

/// The built-in repository is private and no token can be found.
fn a_private_repository(sandbox: &Sandbox) {
    sandbox.put_in_home(
        ".config/rachi/wallpapers/repos.toml",
        "[[repo]]\nid = \"public\"\nkind = \"private\"\n",
    );
}

fn not_a_clone(clone: &Path) {
    for marker in ["wall.toml", "sources.toml"] {
        std::fs::remove_file(clone.join(marker)).expect("a marker of the clone");
    }
}

fn a_clone_with_previews(clone: &Path) {
    crate::common::add_previews(clone);
}

fn a_clone_with_nothing_local(clone: &Path) {
    std::fs::remove_dir_all(clone.join("local/objects")).expect("the objects");
}

fn a_clone_that_knows_a_wallhaven_picture(clone: &Path) {
    std::fs::write(
        clone.join("local/index.json"),
        r#"{"ids": {"wallhaven:abc123": {"skipped": "filtered: known"}}}"#,
    )
    .expect("an index");
}

fn a_clone_with_a_query(clone: &Path, limit: u32) {
    let text = format!(
        "[[query]]\ngenre = \"landscape\"\nsource = \"wallhaven\"\nq = \"forest\"\nlimit = {limit}\n"
    );
    std::fs::write(clone.join("queries.toml"), text).expect("a queries file");
}

fn a_clone_with_a_query_that_asks_for_nothing(clone: &Path) {
    a_clone_with_a_query(clone, 0);
}

fn a_clone_with_a_query_nobody_answers(clone: &Path) {
    a_clone_with_a_query(clone, 1);
}

fn a_clone_with_a_private_store(clone: &Path) {
    let stores = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/rachi-wallpaper/tests/fixtures/stores-private.toml");
    std::fs::copy(stores, clone.join("local/stores.toml")).expect("the private store");
}

fn a_clone_without_findings(clone: &Path) {
    let entry = "[[image]]\nid = \"landscape-001\"\nlicence = \"CC0-1.0\"\nauthor = \"Rachi Studio\"\n\
                 sha256 = \"a598658d18f21dd9c884ab0fab193f392f901588aa5220d36d1907d998c84edd\"\n";
    std::fs::write(clone.join("sources.toml"), entry).expect("the sources of the clone");
}

/// The sandbox runs no command that changes the machine, so the first apply
/// stops at the package step and leaves a record that was not finished.
fn an_arch_machine_that_was_adopted_in_part(sandbox: &Sandbox) {
    sandbox.an_arch_machine();
    sandbox.rachi(&["adopt"]);
}

fn the_manifest_is_broken(world: &World) {
    world.write_manifest("[pacman");
}

/// One package is there at an older version, another one is wanted.
fn a_package_is_installed(world: &World) {
    world.pacman.put("viewer", "1.0");
    world.write_manifest("[pacman]\npackages = [\"editor\"]\n");
}

fn the_next_change_fails(world: &World) {
    a_package_is_installed(world);
    world.pacman.fail_after(0);
}

fn a_change_needs_a_person(world: &World) {
    a_package_is_installed(world);
    world.need_confirmation();
}

fn niri_is_installed(sandbox: &Sandbox) {
    sandbox.put(
        "usr/share/rachi/modules/wm/niri.toml",
        "id = \"niri\"\nkind = \"wm\"\ncontract = 1\ncaps = [\"layout.scrolling\"]\n",
    );
}

fn a_greeter_toml_nobody_can_read(sandbox: &Sandbox) {
    sandbox.put("etc/rachi/greeter.toml", "wm = [");
}

fn a_wm_toml_nobody_can_parse(sandbox: &Sandbox) {
    sandbox.put_in_home(".config/rachi/wm.toml", "bind = [");
}

fn hyprland_is_the_default(sandbox: &Sandbox) {
    sandbox.put("etc/rachi/greeter.toml", "wm = \"hyprland\"\n");
}

fn a_wm_toml_that_sets_super_q_and_hyprland(sandbox: &Sandbox) {
    sandbox.put_in_home(".config/rachi/wm.toml", "[bind.\"Super+Q\"]\noff = true\n");
    hyprland_is_the_default(sandbox);
}

fn a_module_is_installed(sandbox: &Sandbox) {
    sandbox.put(
        "usr/share/rachi/modules/pkg/flatpak.toml",
        "id = \"flatpak\"\nkind = \"pkg\"\ncontract = 1\n",
    );
}

fn a_system_module_is_installed(sandbox: &Sandbox) {
    sandbox.put(
        "usr/share/rachi/modules/shell/fish.toml",
        "id = \"fish\"\nkind = \"shell\"\ncontract = 1\ncaps = [\"shell.lock\"]\n",
    );
}

fn a_user_module_is_enabled(sandbox: &Sandbox) {
    a_module_is_installed(sandbox);
    sandbox.write_user_modules("schema = 1\nenabled = [\"pkg.flatpak\"]\n");
}

fn the_filesystem_module_is_enabled(sandbox: &Sandbox) {
    sandbox.put(
        "usr/share/rachi/modules/fs/btrfs.toml",
        "id = \"btrfs\"\nkind = \"fs\"\ncontract = 1\n",
    );
    sandbox.put(
        "etc/rachi/modules.toml",
        "schema = 1\nenabled = [\"fs.btrfs\"]\n",
    );
}

fn a_system_module_is_installed_and_enabled(sandbox: &Sandbox) {
    a_system_module_is_installed(sandbox);
    sandbox.put(
        "etc/rachi/modules.toml",
        "schema = 1\nenabled = [\"shell.fish\"]\n",
    );
}

fn a_modules_list_nobody_can_read(sandbox: &Sandbox) {
    sandbox.put("etc/rachi/modules.toml", "enabled = 3\n");
}

fn open_transaction(sandbox: &Sandbox) {
    assert_json_ok(&sandbox.rachi(&["tx", "begin"]), ExitCode::Ok);
}

fn booted_from_a_snapshot(sandbox: &Sandbox) {
    sandbox.put("run/rachi/snapboot", "");
}

fn user_layer_refused_by_the_schema(sandbox: &Sandbox) {
    sandbox.write_user_config("[snapboot]\nhome = \"sometimes\"\n");
}

/// The tokens of the repository, and a place nothing can be written to: a directory under a regular file.
const DESIGN_TOKENS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/tokens");
const UNDER_A_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml/theme");

/// The catalogs the shell package ships.
const SHELL_CATALOGS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/rachi-shell/i18n");

/// The base theme of the package, built from the tokens of the repository.
fn a_base_theme(sandbox: &Sandbox) {
    let base = rachi_theme::build(Path::new(DESIGN_TOKENS)).expect("design/tokens builds");
    let theme_dir = rachi_paths::SystemPaths::new("").theme_dir();
    for (scheme, theme) in &base.themes {
        let file = theme_dir.join(format!("Theme-{scheme}.json"));
        sandbox.put(&file.display().to_string(), &theme.to_string());
    }
}

fn a_language_file_that_does_not_read(sandbox: &Sandbox) {
    sandbox.put_in_home(".config/rachi/locale.toml", "language = [\n");
}

fn a_user_ui_file_the_schema_refuses(sandbox: &Sandbox) {
    sandbox.put_in_home(
        ".config/rachi/ui.toml",
        "tempo = \"sometimes\"\neffects = \"sometimes\"\ntheme_transition = \"sometimes\"\n",
    );
}

fn user_layer_differs_from_the_defaults(sandbox: &Sandbox) {
    sandbox.write_user_config("[snapboot]\nhome = \"overlay\"\n");
}

fn open_transaction_and_refused_user_layer(sandbox: &Sandbox) {
    open_transaction(sandbox);
    user_layer_refused_by_the_schema(sandbox);
}

fn home_named_by_the_user_database(sandbox: &Sandbox) {
    sandbox.name_home_in_user_database();
}

fn open_transaction_and_home_in_the_user_database(sandbox: &Sandbox) {
    open_transaction(sandbox);
    sandbox.name_home_in_user_database();
}

fn refused_user_layer_and_home_in_the_user_database(sandbox: &Sandbox) {
    user_layer_refused_by_the_schema(sandbox);
    sandbox.name_home_in_user_database();
}

fn rolled_back_and_not_restarted(sandbox: &Sandbox) {
    sandbox.put("run/rachi/reboot-pending", "");
}

fn transaction_left_by_another_boot(sandbox: &Sandbox) {
    open_transaction(sandbox);
    sandbox.reboot();
}

fn unreadable_snapshots(sandbox: &Sandbox) {
    sandbox.put("sandbox/snapshots.json", "not a store");
}

fn a_system_that_counts_its_starts(sandbox: &Sandbox) {
    sandbox.put(
        "etc/mkinitcpio.d/linux.preset",
        "default_uki=\"/efi/EFI/Linux/rachios.efi\"\n",
    );
    sandbox.put("efi/EFI/rachi/bootcount/current+0", "");
}

fn a_system_that_fell_back(sandbox: &Sandbox) {
    open_transaction(sandbox);
    a_system_that_counts_its_starts(sandbox);
    sandbox.put(
        "run/rachi/snapboot",
        "{\"snapshot\":1,\"reason\":\"bootcount\"}",
    );
}

fn an_arch_machine(sandbox: &Sandbox) {
    sandbox.an_arch_machine();
}

fn nixos(sandbox: &Sandbox) {
    sandbox.a_machine_with_id("nixos");
}

fn cachyos(sandbox: &Sandbox) {
    sandbox.a_machine_with_id("cachyos");
}

fn debian(sandbox: &Sandbox) {
    sandbox.a_machine_with_id("debian");
}

fn already_rachios(sandbox: &Sandbox) {
    sandbox.an_arch_machine();
    sandbox.put("etc/rachi/install.toml", "mode = \"installed\"\n");
}

fn a_service_plugin(sandbox: &Sandbox) {
    sandbox.install_plugin("b.sync", "service", "0.3.1");
}

/// An enabled plugin with a user service whose unit cannot be stopped.
fn an_enabled_service_whose_unit_fails(sandbox: &Sandbox) {
    sandbox.install_service_plugin("b.sync", "run.sh", 0o755);
    sandbox.put_in_home(
        ".local/state/rachi/plugins-enabled.json",
        r#"{"schemaVersion":1,"enabled":["b.sync"]}"#,
    );
    sandbox.put("sandbox/systemctl-fails", "");
}

fn a_package(sandbox: &Sandbox) {
    sandbox.package_plugin("a.clock", "1.0.0", "one");
}

fn an_installed_package(sandbox: &Sandbox) {
    a_package(sandbox);
    sandbox.install_package("a.clock");
}

fn a_package_with_an_update(sandbox: &Sandbox) {
    an_installed_package(sandbox);
    sandbox.package_plugin("a.clock", "2.0.0", "two");
}

fn an_updated_package(sandbox: &Sandbox) {
    a_package_with_an_update(sandbox);
    sandbox.update_package("a.clock");
}

fn an_installed_package_then_an_older_one(sandbox: &Sandbox) {
    a_package_with_an_update(sandbox);
    sandbox.update_package("a.clock");
    sandbox.package_plugin("a.clock", "1.5.0", "old");
}

fn a_system_plugin(sandbox: &Sandbox) {
    sandbox.put(
        "usr/share/rachi/plugins/a.clock/manifest.json",
        r#"{"schemaVersion":1,"id":"a.clock","version":"1.0.0","api":"1","kinds":["service"]}"#,
    );
}

fn an_interrupted_update(sandbox: &Sandbox) {
    an_installed_package(sandbox);
    std::fs::write(
        sandbox
            .plugin_receipt("a.clock")
            .with_file_name(".a.clock.change-journal.json"),
        r#"{"id":"a.clock","kind":"update","ops":[],"discard":[],"raised":false}"#,
    )
    .unwrap();
}

fn an_installed_package_with_a_note(sandbox: &Sandbox) {
    an_installed_package(sandbox);
    std::fs::write(sandbox.user_plugin_dir("a.clock").join("note.txt"), "mine").unwrap();
}

fn a_package_with_a_binary(sandbox: &Sandbox) {
    a_package(sandbox);
    std::fs::write(sandbox.package_dir("a.clock").join("run.exe"), "MZ").unwrap();
}

fn a_package_with_findings(sandbox: &Sandbox) {
    a_package(sandbox);
    sandbox.package_plugin_manifest(
        "a.clock",
        r#"{"schemaVersion":1,"id":"a.clock","version":"1.0.0","api":"1","kinds":["shell"]}"#,
    );
}

fn an_installed_package_then_one_with_findings(sandbox: &Sandbox) {
    an_installed_package(sandbox);
    sandbox.package_plugin_manifest(
        "a.clock",
        r#"{"schemaVersion":1,"id":"a.clock","version":"2.0.0","api":"1","kinds":["shell"]}"#,
    );
}

const QML_WITH_A_PROCESS: &str = "import QtQuick\n\nItem {\n    Process {}\n}\n";

fn a_package_with_qml_findings(sandbox: &Sandbox) {
    sandbox.package_plugin("a.clock", "1.0.0", QML_WITH_A_PROCESS);
}

fn an_installed_package_then_one_with_qml_findings(sandbox: &Sandbox) {
    an_installed_package(sandbox);
    sandbox.package_plugin("a.clock", "2.0.0", QML_WITH_A_PROCESS);
}

fn a_package_without_a_manifest(sandbox: &Sandbox) {
    std::fs::create_dir_all(sandbox.package_dir("a.clock")).unwrap();
}

fn a_full_target(sandbox: &Sandbox) {
    std::fs::create_dir_all(sandbox.home().join("taken")).unwrap();
    std::fs::write(sandbox.home().join("taken/file"), "x").unwrap();
}

fn a_changed_plugin(sandbox: &Sandbox) {
    a_service_plugin(sandbox);
    std::fs::write(
        sandbox.user_plugin_dir("b.sync").join("Widget.qml"),
        "changed\n",
    )
    .expect("a changed file");
}

fn a_directory_without_receipt(sandbox: &Sandbox) {
    sandbox.plugin_directory("b.sync", "service");
}

fn a_bar_widget_and_a_shell_without_slots(sandbox: &Sandbox) {
    sandbox.install_plugin("b.sync", "bar-widget", "0.3.1");
    sandbox.enabled_shell("other", &["shell.lock"]);
}

fn a_shell_with_a_bar(sandbox: &Sandbox) {
    sandbox.enabled_shell("rachi", &["shell.bar"]);
}

/// A bar whose user took the layout indicator off: `add` has a module of the bar to put back.
fn a_bar_without_its_layout(sandbox: &Sandbox) {
    a_shell_with_a_bar(sandbox);
    sandbox.put_in_home(
        ".config/rachi/bar.toml",
        "edits = [{ op = \"remove\", id = \"layout\" }]\n",
    );
}

const HOME_KEY: &str = "snapshots.snapboot.home";

const TABLE: &[Row] = &[
    gives("state", 0),
    refuses("state", 2, "input.invalid").with(&["everything"]),
    gives("doctor", 0),
    refuses("doctor", 2, "input.invalid").with(&["--fix=yes"]),
    refuses("doctor", 3, "auth.required")
        .with(&["--fix"])
        .as_user(),
    gives("doctor", 4).on(booted_from_a_snapshot),
    gives("snap list", 0),
    gives("snap list", 0).as_user(),
    refuses("snap list", 1, "internal.error").on(unreadable_snapshots),
    refuses("snap list", 2, "input.invalid").with(&["--all"]),
    gives("snap pin", 0).with(&["root/1"]).on(open_transaction),
    refuses("snap pin", 2, "snapshot.unknown").with(&["root/1"]),
    refuses("snap pin", 5, "system.snapshot_boot")
        .with(&["root/1"])
        .on(booted_from_a_snapshot),
    refuses("snap pin", 2, "input.invalid").with(&["the last one"]),
    refuses("snap pin", 3, "auth.required")
        .with(&["root/1"])
        .as_user(),
    gives("snap unpin", 0)
        .with(&["root/1"])
        .on(open_transaction),
    refuses("snap unpin", 2, "snapshot.unknown").with(&["root/1"]),
    refuses("snap unpin", 5, "system.snapshot_boot")
        .with(&["root/1"])
        .on(booted_from_a_snapshot),
    refuses("snap unpin", 3, "auth.required")
        .with(&["root/1"])
        .as_user(),
    gives("snap cancel", 0).on(a_system_that_counts_its_starts),
    refuses("snap cancel", 1, "internal.error"),
    refuses("snap cancel", 2, "input.invalid").with(&["now"]),
    refuses("snap cancel", 3, "auth.required").as_user(),
    gives("snap confirm", 0).on(a_system_that_fell_back),
    refuses("snap confirm", 1, "snapshot.not_started"),
    refuses("snap confirm", 2, "input.invalid").with(&["now"]),
    refuses("snap confirm", 3, "auth.required").as_user(),
    gives("tx begin", 0),
    refuses("tx begin", 1, "tx.busy").on(open_transaction),
    refuses("tx begin", 1, "system.reboot_pending").on(rolled_back_and_not_restarted),
    refuses("tx begin", 1, "tx.open").on(transaction_left_by_another_boot),
    refuses("tx begin", 2, "input.invalid").with(&["--who", "nobody"]),
    refuses("tx begin", 3, "auth.required").as_user(),
    refuses("tx begin", 5, "system.snapshot_boot").on(booted_from_a_snapshot),
    refuses("tx begin", 6, "module.unsupported").with(&["--home"]),
    gives("tx commit", 0).on(open_transaction),
    gives("tx commit", 0)
        .on(open_transaction_and_home_in_the_user_database)
        .without_home(),
    refuses("tx commit", 1, "internal.error")
        .on(open_transaction)
        .without_home(),
    refuses("tx commit", 1, "tx.none"),
    refuses("tx commit", 1, "system.reboot_pending").on(rolled_back_and_not_restarted),
    refuses("tx commit", 2, "input.invalid").with(&["now"]),
    refuses("tx commit", 3, "auth.required")
        .on(open_transaction)
        .as_user(),
    refuses("tx commit", 4, "config.invalid").on(open_transaction_and_refused_user_layer),
    refuses("tx commit", 5, "system.snapshot_boot").on(booted_from_a_snapshot),
    gives("tx rollback", 0).on(open_transaction),
    refuses("tx rollback", 1, "tx.none"),
    refuses("tx rollback", 1, "system.reboot_pending").on(rolled_back_and_not_restarted),
    refuses("tx rollback", 2, "tx.unknown").with(&["20260101-000000-0001"]),
    refuses("tx rollback", 2, "input.invalid").with(&["not an id"]),
    refuses("tx rollback", 3, "auth.required")
        .on(open_transaction)
        .as_user(),
    refuses("tx rollback", 5, "system.snapshot_boot").on(booted_from_a_snapshot),
    gives("tx list", 0),
    gives("tx list", 0).as_user(),
    refuses("tx list", 1, "internal.error").on(unreadable_snapshots),
    refuses("tx list", 2, "input.invalid").with(&["--all"]),
    gives("config get", 0).with(&[HOME_KEY]),
    refuses("config get", 1, "internal.error")
        .with(&[HOME_KEY])
        .without_home(),
    refuses("config get", 2, "config.unknown_key").with(&["snapshots.no.such"]),
    refuses("config get", 2, "input.invalid"),
    refuses("config get", 4, "config.invalid")
        .with(&[HOME_KEY])
        .on(user_layer_refused_by_the_schema),
    gives("config set", 0).with(&[HOME_KEY, "overlay"]),
    refuses("config set", 1, "internal.error")
        .with(&[HOME_KEY, "overlay"])
        .without_home(),
    refuses("config set", 2, "config.unknown_key").with(&["snapshots.no.such", "1"]),
    refuses("config set", 2, "input.invalid").with(&[HOME_KEY, "sometimes"]),
    gives("config validate", 0),
    gives("config validate", 0)
        .on(home_named_by_the_user_database)
        .without_home(),
    refuses("config validate", 1, "internal.error").without_home(),
    refuses("config validate", 2, "input.invalid").with(&["snapshots"]),
    gives("config validate", 4).on(user_layer_refused_by_the_schema),
    gives("config validate", 4)
        .on(refused_user_layer_and_home_in_the_user_database)
        .without_home(),
    gives("config diff", 0),
    refuses("config diff", 1, "internal.error").without_home(),
    refuses("config diff", 2, "input.invalid").with(&["snapshots"]),
    gives("config diff", 4).on(user_layer_differs_from_the_defaults),
    refuses("config diff", 4, "config.invalid").on(user_layer_refused_by_the_schema),
    gives("config reset", 0).on(user_layer_differs_from_the_defaults),
    refuses("config reset", 1, "internal.error").without_home(),
    refuses("config reset", 2, "config.unknown_key").with(&["snapshots.no.such"]),
    gives("pkg search", 0).with(&["editor"]),
    refuses("pkg search", 2, "input.invalid"),
    refuses("pkg search", 6, "module.unsupported").with(&["editor", "--via", "flatpak"]),
    gives("pkg info", 0).with(&["editor"]),
    refuses("pkg info", 2, "pkg.not_found").with(&["nobody"]),
    refuses("pkg info", 6, "module.unsupported").with(&["editor", "--via", "flatpak"]),
    gives("pkg list", 0),
    refuses("pkg list", 2, "input.invalid").with(&["--via", "nobody"]),
    refuses("pkg list", 6, "module.unsupported").with(&["--via", "flatpak"]),
    gives("pkg diff", 0),
    refuses("pkg diff", 2, "input.invalid").with(&["everything"]),
    refuses("pkg diff", 4, "pkg.manifest_invalid").with_packages(the_manifest_is_broken),
    gives("pkg install", 0).with(&["editor"]),
    refuses("pkg install", 1, "pkg.failed")
        .with(&["editor"])
        .with_packages(the_next_change_fails),
    refuses("pkg install", 2, "pkg.not_found").with(&["nobody"]),
    refuses("pkg install", 3, "auth.required")
        .with(&["editor"])
        .with_packages(World::need_confirmation),
    refuses("pkg install", 4, "pkg.manifest_invalid")
        .with(&["editor"])
        .with_packages(the_manifest_is_broken),
    refuses("pkg install", 6, "module.unsupported").with(&["editor", "--via", "flatpak"]),
    gives("pkg remove", 0)
        .with(&["viewer"])
        .with_packages(a_package_is_installed),
    refuses("pkg remove", 1, "pkg.failed")
        .with(&["viewer"])
        .with_packages(the_next_change_fails),
    refuses("pkg remove", 2, "input.invalid"),
    refuses("pkg remove", 3, "auth.required")
        .with(&["viewer"])
        .with_packages(a_change_needs_a_person),
    refuses("pkg remove", 4, "pkg.manifest_invalid")
        .with(&["viewer"])
        .with_packages(the_manifest_is_broken),
    refuses("pkg remove", 6, "module.unsupported").with(&["viewer", "--via", "flatpak"]),
    gives("pkg update", 0),
    refuses("pkg update", 1, "pkg.failed").with_packages(the_next_change_fails),
    refuses("pkg update", 2, "input.invalid").with(&["everything"]),
    refuses("pkg update", 3, "auth.required").with_packages(a_change_needs_a_person),
    refuses("pkg update", 4, "pkg.manifest_invalid").with_packages(the_manifest_is_broken),
    refuses("pkg update", 6, "module.unsupported").with(&["--via", "flatpak"]),
    gives("pkg sync", 0),
    refuses("pkg sync", 1, "pkg.failed").with_packages(the_next_change_fails),
    refuses("pkg sync", 2, "input.invalid").with(&["everything"]),
    refuses("pkg sync", 3, "auth.required").with_packages(a_change_needs_a_person),
    refuses("pkg sync", 4, "pkg.manifest_invalid").with_packages(the_manifest_is_broken),
    gives("kbd list", 0).on(Sandbox::put_xkb_fixture),
    refuses("kbd list", 2, "input.invalid").with(&["everything"]),
    gives("kbd preview", 0)
        .with(&["us"])
        .on(Sandbox::put_xkb_fixture),
    refuses("kbd preview", 2, "input.invalid")
        .with(&["xx"])
        .on(Sandbox::put_xkb_fixture),
    gives("layout get", 0),
    refuses("layout get", 2, "input.invalid").with(&["--workspace", "99"]),
    gives("layout list", 0),
    refuses("layout list", 2, "input.invalid").with(&["everything"]),
    gives("layout set", 0).with(&["floating"]),
    refuses("layout set", 2, "input.invalid").with(&["spiral"]),
    gives("layout set", 0).with(&["tiling"]),
    refuses("layout set", 6, "module.unsupported")
        .with(&["tiling"])
        .on_a_bare_compositor(),
    gives("layout next", 0),
    refuses("layout next", 2, "input.invalid").with(&["--workspace", "99"]),
    gives("wm list", 0),
    refuses("wm list", 2, "input.invalid").with(&["everything"]),
    gives("wm info", 0).with(&["niri"]).on(niri_is_installed),
    refuses("wm info", 2, "input.invalid").with(&["sway"]),
    refuses("wm info", 2, "module.not_installed").with(&["niri"]),
    refuses("wm info", 6, "module.deferred").with(&["hyprland"]),
    gives("wm caps", 0).on(niri_is_installed),
    refuses("wm caps", 2, "input.invalid").with(&["everything"]),
    refuses("wm caps", 2, "module.not_installed"),
    gives("wm state", 0),
    refuses("wm state", 1, "internal.error").without_daemon(),
    refuses("wm state", 2, "input.invalid").with(&["everything"]),
    gives("lock", 0).with(&["--dry-run"]),
    refuses("lock", 1, "lock.timeout").with(&["--timeout-ms", "200"]),
    refuses("lock", 2, "input.invalid").with(&["--timeout-ms", "soon"]),
    gives("summon", 0).with(&["org.example.Files", "--dry-run"]),
    refuses("summon", 1, "internal.error")
        .with(&["org.example.Files", "--dry-run"])
        .without_daemon(),
    refuses("summon", 2, "input.invalid").with(&["nothing.here"]),
    refuses("summon", 2, "input.invalid"),
    gives("sys watch", 0).with(&["--count", "1", "--interval-ms", "10"]),
    refuses("sys watch", 2, "input.invalid").with(&["--interval-ms", "soon"]),
    gives("notify list", 0),
    refuses("notify list", 1, "internal.error").without_daemon(),
    refuses("notify list", 2, "input.invalid").with(&["everything"]),
    gives("notify clear", 0),
    gives("notify clear", 0).with(&["--dry-run"]),
    refuses("notify clear", 1, "internal.error").without_daemon(),
    refuses("notify clear", 2, "input.invalid").with(&["everything"]),
    gives("notify dnd", 0),
    gives("notify dnd", 0).with(&["on"]),
    gives("notify dnd", 0).with(&["off", "--dry-run"]),
    refuses("notify dnd", 1, "internal.error").without_daemon(),
    refuses("notify dnd", 2, "input.invalid").with(&["maybe"]),
    gives("notify dnd", 0).with(&["toggle"]),
    gives("notify dismiss", 0).with(&["1"]),
    gives("notify dismiss", 0).with(&["1", "--dry-run"]),
    refuses("notify dismiss", 1, "internal.error")
        .with(&["1"])
        .without_daemon(),
    refuses("notify dismiss", 2, "input.invalid").with(&["first"]),
    gives("notify dismiss", 0).with(&["--last"]),
    gives("notify dismiss", 0).with(&["--all", "--dry-run"]),
    refuses("notify dismiss", 2, "input.invalid").with(&["--last", "--all"]),
    refuses("notify dismiss", 2, "input.invalid"),
    gives("notify send", 0).with(&["Hello", "a body"]),
    gives("notify send", 0).with(&["Hello", "--dry-run"]),
    refuses("notify send", 2, "input.invalid").with(&["Hello", "--value", "101"]),
    refuses("notify send", 6, "notify.no_server")
        .with(&["Hello"])
        .without_daemon(),
    gives("wm set-default", 0).with(&["niri"]),
    gives("wm set-default", 0).with(&["niri", "--dry-run"]),
    refuses("wm set-default", 2, "input.invalid").with(&["sway"]),
    refuses("wm set-default", 3, "auth.required")
        .with(&["niri"])
        .as_user(),
    refuses("wm set-default", 4, "module.config_invalid")
        .with(&["niri"])
        .on(a_greeter_toml_nobody_can_read),
    refuses("wm set-default", 6, "module.deferred").with(&["hyprland"]),
    gives("wm generate", 0),
    gives("wm generate", 0).with(&["--dry-run"]),
    gives("wm generate", 0)
        .with(&["--defaults"])
        .on(a_wm_toml_nobody_can_parse),
    refuses("wm generate", 1, "internal.error").without_home(),
    refuses("wm generate", 2, "input.invalid").with(&["everything"]),
    refuses("wm generate", 4, "config.invalid").on(a_wm_toml_nobody_can_parse),
    refuses("wm generate", 6, "module.deferred").on(hyprland_is_the_default),
    gives("keys list", 0),
    refuses("keys list", 2, "input.invalid").with(&["everything"]),
    refuses("keys list", 4, "config.invalid").on(a_wm_toml_nobody_can_parse),
    gives("keys conflicts", 0),
    refuses("keys conflicts", 2, "input.invalid").with(&["everything"]),
    refuses("keys conflicts", 4, "config.invalid").on(a_wm_toml_nobody_can_parse),
    gives("keys set", 0).with(&["Super+F5", "--action", "window.close"]),
    gives("keys set", 0).with(&["Super+F5", "--action", "window.close", "--dry-run"]),
    refuses("keys set", 1, "internal.error")
        .with(&["Super+F5", "--action", "window.close"])
        .without_home(),
    refuses("keys set", 2, "input.invalid").with(&["Mod+F5", "--action", "window.close"]),
    refuses("keys set", 2, "input.invalid").with(&["Super+F5"]),
    refuses("keys set", 4, "config.invalid")
        .with(&["Super+F5", "--action", "window.close"])
        .on(a_wm_toml_nobody_can_parse),
    refuses("keys set", 6, "module.deferred")
        .with(&["Super+F5", "--action", "window.close"])
        .on(hyprland_is_the_default),
    gives("keys unset", 0).with(&["Super+Q"]),
    refuses("keys unset", 2, "input.invalid").with(&["Mod+Q"]),
    refuses("keys unset", 1, "internal.error")
        .with(&["Super+Q"])
        .without_home(),
    refuses("keys unset", 4, "config.invalid")
        .with(&["Super+Q"])
        .on(a_wm_toml_nobody_can_parse),
    refuses("keys unset", 6, "module.deferred")
        .with(&["Super+Q"])
        .on(hyprland_is_the_default),
    gives("keys reset", 0),
    gives("keys reset", 0).with(&["Super+Q", "--dry-run"]),
    refuses("keys reset", 2, "input.invalid").with(&["Mod+Q"]),
    refuses("keys reset", 1, "internal.error").without_home(),
    refuses("keys reset", 4, "config.invalid").on(a_wm_toml_nobody_can_parse),
    refuses("keys reset", 6, "module.deferred")
        .with(&["Super+Q"])
        .on(a_wm_toml_that_sets_super_q_and_hyprland),
    gives("bar preset", 0)
        .with(&["floating"])
        .on(a_shell_with_a_bar),
    gives("bar preset", 0)
        .with(&["islands", "--dry-run"])
        .on(a_shell_with_a_bar),
    refuses("bar preset", 6, "module.unsupported").with(&["compact"]),
    refuses("bar preset", 2, "input.invalid"),
    gives("bar position", 0)
        .with(&["bottom"])
        .on(a_shell_with_a_bar),
    refuses("bar position", 6, "module.unsupported").with(&["top"]),
    refuses("bar position", 2, "input.invalid").with(&["middle"]),
    gives("bar module list", 0).on(a_shell_with_a_bar),
    refuses("bar module list", 6, "module.unsupported"),
    refuses("bar module list", 2, "input.invalid").with(&["everything"]),
    gives("bar module add", 0)
        .with(&["layout", "--lane", "end", "--index", "1"])
        .on(a_bar_without_its_layout),
    refuses("bar module add", 6, "module.unsupported").with(&["clock", "--lane", "start"]),
    refuses("bar module add", 2, "input.invalid").with(&["clock", "--lane", "middle"]),
    gives("bar module remove", 0)
        .with(&["clock", "--dry-run"])
        .on(a_shell_with_a_bar),
    refuses("bar module remove", 6, "module.unsupported").with(&["clock"]),
    refuses("bar module remove", 2, "input.invalid"),
    gives("bar module move", 0)
        .with(&["clock", "--lane", "center", "--monitor", "DP-1"])
        .on(a_shell_with_a_bar),
    refuses("bar module move", 6, "module.unsupported")
        .with(&["clock", "--lane", "end", "--index", "1"]),
    refuses("bar module move", 2, "input.invalid").with(&["clock"]),
    gives("bar show", 0).on(a_shell_with_a_bar),
    refuses("bar show", 6, "module.unsupported"),
    refuses("bar show", 2, "input.invalid").with(&["everything"]),
    gives("bar get", 0).on(a_shell_with_a_bar),
    gives("bar get", 0)
        .with(&["position"])
        .on(a_shell_with_a_bar),
    refuses("bar get", 6, "module.unsupported").with(&["position"]),
    refuses("bar get", 2, "input.invalid").with(&["position", "size"]),
    gives("bar set", 0)
        .with(&["size", "l"])
        .on(a_shell_with_a_bar),
    refuses("bar set", 6, "module.unsupported").with(&["position", "top"]),
    refuses("bar set", 2, "input.invalid").with(&["position"]),
    gives("bar reset", 0).on(a_shell_with_a_bar),
    gives("bar reset", 0)
        .with(&["--monitor", "DP-1", "--dry-run"])
        .on(a_shell_with_a_bar),
    refuses("bar reset", 6, "module.unsupported"),
    refuses("bar reset", 2, "input.invalid").with(&["--monitor"]),
    gives("plugin list", 0),
    gives("plugin list", 0).on(a_service_plugin),
    refuses("plugin list", 2, "input.invalid").with(&["everything"]),
    gives("plugin install", 0)
        .with(&["@packages/a.clock"])
        .on(a_package),
    gives("plugin install", 0)
        .with(&["@packages/a.clock", "--dry-run"])
        .on(a_package),
    refuses("plugin install", 2, "plugin.source_foreign").with(&["/nowhere"]),
    refuses("plugin install", 2, "plugin.source_invalid")
        .with(&["@packages/a.clock"])
        .on(a_package_without_a_manifest),
    refuses("plugin install", 2, "plugin.path_outside_whitelist")
        .with(&["@packages/a.clock"])
        .on(a_package_with_a_binary),
    refuses("plugin install", 4, "plugin.manifest_invalid")
        .with(&["@packages/a.clock"])
        .on(a_package_with_findings),
    refuses("plugin install", 4, "plugin.manifest_invalid")
        .with(&["@packages/a.clock", "--dry-run"])
        .on(a_package_with_findings),
    refuses("plugin install", 4, "plugin.qml_invalid")
        .with(&["@packages/a.clock"])
        .on(a_package_with_qml_findings),
    refuses("plugin install", 4, "plugin.qml_invalid")
        .with(&["@packages/a.clock", "--dry-run"])
        .on(a_package_with_qml_findings),
    refuses("plugin install", 1, "plugin.already_installed")
        .with(&["@packages/a.clock"])
        .on(an_installed_package),
    refuses("plugin install", 2, "input.invalid"),
    gives("plugin update", 0)
        .with(&["@packages/a.clock"])
        .on(a_package_with_an_update),
    gives("plugin update", 0)
        .with(&["@packages/a.clock", "--dry-run"])
        .on(a_package_with_an_update),
    refuses("plugin update", 2, "plugin.downgrade_refused")
        .with(&["@packages/a.clock"])
        .on(an_installed_package_then_an_older_one),
    refuses("plugin update", 2, "plugin.downgrade_refused")
        .with(&["@packages/a.clock", "--dry-run"])
        .on(an_installed_package_then_an_older_one),
    gives("plugin update", 0)
        .with(&["@packages/a.clock", "--allow-downgrade"])
        .on(an_installed_package_then_an_older_one),
    refuses("plugin update", 1, "plugin.recovery_pending")
        .with(&["@packages/a.clock"])
        .on(an_interrupted_update),
    gives("plugin recover", 0)
        .with(&["a.clock"])
        .on(an_interrupted_update),
    gives("plugin recover", 0)
        .with(&["a.clock", "--dry-run"])
        .on(an_interrupted_update),
    gives("plugin recover", 0).with(&["ghost"]),
    gives("plugin revision bump", 0)
        .with(&["--system", "--transaction", "42-1"])
        .on(a_system_plugin),
    gives("plugin revision bump", 0)
        .with(&["--system", "--dry-run"])
        .on(a_system_plugin),
    refuses("plugin revision bump", 2, "input.invalid").with(&["--system", "--transaction", "a b"]),
    refuses("plugin revision bump", 2, "input.invalid"),
    refuses("plugin recover", 2, "input.invalid"),
    gives("plugin loads", 0),
    refuses("plugin loads", 2, "input.invalid"),
    refuses("plugin update", 4, "plugin.manifest_invalid")
        .with(&["@packages/a.clock"])
        .on(an_installed_package_then_one_with_findings),
    refuses("plugin update", 4, "plugin.manifest_invalid")
        .with(&["@packages/a.clock", "--dry-run"])
        .on(an_installed_package_then_one_with_findings),
    refuses("plugin update", 4, "plugin.qml_invalid")
        .with(&["@packages/a.clock"])
        .on(an_installed_package_then_one_with_qml_findings),
    refuses("plugin update", 4, "plugin.qml_invalid")
        .with(&["@packages/a.clock", "--dry-run"])
        .on(an_installed_package_then_one_with_qml_findings),
    refuses("plugin update", 2, "plugin.not_installed")
        .with(&["@packages/a.clock"])
        .on(a_package),
    refuses("plugin update", 2, "plugin.source_foreign").with(&["/nowhere"]),
    refuses("plugin update", 2, "input.invalid"),
    gives("plugin rollback", 0)
        .with(&["a.clock"])
        .on(an_updated_package),
    gives("plugin rollback", 0)
        .with(&["a.clock", "--dry-run"])
        .on(an_updated_package),
    refuses("plugin rollback", 1, "plugin.no_previous")
        .with(&["a.clock"])
        .on(an_installed_package),
    refuses("plugin rollback", 2, "plugin.not_installed").with(&["ghost"]),
    refuses("plugin rollback", 2, "input.invalid"),
    gives("plugin uninstall", 0)
        .with(&["a.clock"])
        .on(an_installed_package),
    gives("plugin uninstall", 0)
        .with(&["a.clock", "--dry-run"])
        .on(an_installed_package),
    refuses("plugin uninstall", 1, "plugin.has_unlisted_files")
        .with(&["a.clock"])
        .on(an_installed_package_with_a_note),
    refuses("plugin uninstall", 2, "plugin.not_installed").with(&["ghost"]),
    refuses("plugin uninstall", 2, "input.invalid"),
    gives("plugin new", 0).with(&["a.clock", "--dir", "@home/fresh"]),
    gives("plugin new", 0).with(&["a.clock", "--dir", "@home/fresh", "--dry-run"]),
    refuses("plugin new", 2, "plugin.target_not_empty")
        .with(&["a.clock", "--dir", "@home/taken"])
        .on(a_full_target),
    refuses("plugin new", 2, "input.invalid").with(&["Bad Id", "--dir", "@home/fresh"]),
    refuses("plugin new", 2, "input.invalid"),
    gives("plugin validate", 0).with(&["--installed"]),
    gives("plugin validate", 4)
        .with(&["--installed"])
        .on(a_changed_plugin),
    refuses("plugin validate", 2, "input.invalid"),
    gives("plugin enable", 0)
        .with(&["b.sync"])
        .on(a_service_plugin),
    gives("plugin enable", 0)
        .with(&["b.sync", "--dry-run"])
        .on(a_service_plugin),
    refuses("plugin enable", 2, "plugin.not_installed").with(&["ghost", "--dry-run"]),
    refuses("plugin enable", 6, "module.unsupported")
        .with(&["b.sync", "--dry-run"])
        .on(a_bar_widget_and_a_shell_without_slots),
    refuses("plugin enable", 1, "plugin.not_loadable")
        .with(&["b.sync"])
        .on(a_directory_without_receipt),
    refuses("plugin enable", 2, "plugin.not_installed").with(&["ghost"]),
    refuses("plugin enable", 2, "input.invalid"),
    refuses("plugin enable", 6, "module.unsupported")
        .with(&["b.sync"])
        .on(a_bar_widget_and_a_shell_without_slots),
    gives("plugin disable", 0)
        .with(&["b.sync"])
        .on(a_service_plugin),
    gives("plugin disable", 0)
        .with(&["b.sync", "--dry-run"])
        .on(a_service_plugin),
    refuses("plugin disable", 1, "plugin.service_failed")
        .with(&["b.sync"])
        .on(an_enabled_service_whose_unit_fails),
    refuses("plugin disable", 2, "plugin.not_installed").with(&["ghost"]),
    refuses("plugin disable", 2, "plugin.not_installed").with(&["ghost", "--dry-run"]),
    refuses("plugin disable", 2, "input.invalid"),
    gives("wallpaper repo verify", 0)
        .with(&["--licences"])
        .on_clone(a_clone_without_findings),
    gives("wallpaper repo verify", 4).with(&["--licences"]),
    refuses("wallpaper repo verify", 2, "input.invalid"),
    refuses("wallpaper repo verify", 1, "net.unavailable").with(&["--releases"]),
    refuses("wallpaper repo verify", 1, "net.unavailable").with(&["public"]),
    refuses("wallpaper repo verify", 2, "input.invalid").with(&["public", "--licences"]),
    gives("wallpaper repo list", 0),
    refuses("wallpaper repo list", 2, "input.invalid").on(a_repos_file_without_a_url),
    gives("wallpaper repo add", 0).with(&["rachi-os/rachi-wallpapers"]),
    refuses("wallpaper repo add", 2, "input.invalid").with(&["not a repository"]),
    refuses("wallpaper repo add", 1, "net.unavailable").with(&["ann/walls"]),
    gives("wallpaper repo new", 0).with(&["ann/walls", "--blank", "--dry-run"]),
    refuses("wallpaper repo new", 2, "input.invalid").with(&["ann/walls"]),
    refuses("wallpaper repo new", 3, "auth.required").with(&["ann/walls", "--blank"]),
    gives("wallpaper repo copy", 0).with(&[
        "public",
        "--as",
        "ann/walls",
        "--sets",
        "set-2026.12",
        "--dry-run",
    ]),
    refuses("wallpaper repo copy", 2, "input.invalid").with(&["public", "--private"]),
    refuses("wallpaper repo copy", 3, "auth.required").with(&["public", "--as", "ann/walls"]),
    gives("wallpaper repo sync", 0).on(no_repository_enabled),
    refuses("wallpaper repo sync", 1, "net.unavailable"),
    refuses("wallpaper repo sync", 3, "auth.required").on(a_private_repository),
    refuses("wallpaper repo sync", 2, "input.invalid").with(&["nowhere"]),
    refuses("wallpaper repo add", 3, "auth.required").with(&["ann/walls", "--private"]),
    gives("wallpaper repo remove", 0).with(&["public"]),
    refuses("wallpaper repo remove", 2, "input.invalid").with(&["ghost"]),
    gives("wallpaper maint inbox", 0),
    refuses("wallpaper maint inbox", 2, "input.invalid").on_clone(not_a_clone),
    gives("wallpaper maint library", 0),
    refuses("wallpaper maint library", 2, "input.invalid").on_clone(not_a_clone),
    gives("wallpaper maint gc", 0).with(&["--dry-run"]),
    refuses("wallpaper maint gc", 2, "input.invalid").on_clone(not_a_clone),
    gives("wallpaper maint rename", 0).with(&["city-001", "city-renamed-001"]),
    refuses("wallpaper maint rename", 2, "input.invalid").with(&["ghost", "ghost-001"]),
    gives("wallpaper maint set-build", 0).with(&["everything"]),
    refuses("wallpaper maint set-build", 2, "input.invalid").with(&["Bad Name"]),
    gives("wallpaper maint reject", 0).with(&["city-001"]),
    refuses("wallpaper maint reject", 2, "input.invalid"),
    gives("wallpaper maint add", 0)
        .with(&[
            "city-001",
            "--genre",
            "city",
            "--store",
            "private",
            "--dry-run",
        ])
        .on_clone(a_clone_with_a_private_store),
    gives("wallpaper maint add", 0)
        .with(&["--all-inbox", "--store", "private", "--dry-run"])
        .on_clone(a_clone_with_a_private_store),
    refuses("wallpaper maint add", 2, "input.invalid"),
    gives("wallpaper maint review", 0),
    refuses("wallpaper maint review", 2, "input.invalid").on_clone(not_a_clone),
    gives("wallpaper maint fetch", 0)
        .with(&["https://wallhaven.cc/w/abc123"])
        .on_clone(a_clone_that_knows_a_wallhaven_picture),
    gives("wallpaper maint fetch", 1).with(&["https://wallhaven.cc/w/abc123"]),
    refuses("wallpaper maint fetch", 2, "input.invalid").with(&[
        "https://wallhaven.cc/w/abc123",
        "--atleast",
        "huge",
    ]),
    refuses("wallpaper maint fetch", 2, "input.invalid")
        .with(&["https://wallhaven.cc/w/abc123"])
        .on_clone(not_a_clone),
    gives("wallpaper maint search wallhaven", 0).with(&["forest", "--limit", "0"]),
    refuses("wallpaper maint search wallhaven", 1, "net.unavailable").with(&["forest"]),
    refuses("wallpaper maint search wallhaven", 2, "input.invalid").with(&[
        "forest",
        "--atleast",
        "huge",
    ]),
    refuses("wallpaper maint search wallhaven", 2, "input.invalid")
        .with(&["forest"])
        .on_clone(not_a_clone),
    gives("wallpaper maint search pexels", 0).with(&["forest", "--limit", "0"]),
    refuses("wallpaper maint search pexels", 2, "input.invalid")
        .with(&["forest"])
        .on_clone(not_a_clone),
    refuses("wallpaper maint search pexels", 3, "auth.required").with(&["forest"]),
    gives("wallpaper maint publish", 0)
        .with(&["--dry-run"])
        .on_clone(a_clone_with_nothing_local),
    refuses("wallpaper maint publish", 1, "net.unavailable")
        .with(&["--dry-run"])
        .on_clone(a_clone_with_previews),
    refuses("wallpaper maint publish", 3, "auth.required"),
    refuses("wallpaper maint publish", 2, "input.invalid").on_clone(not_a_clone),
    gives("wallpaper maint crawl zastavok", 0).with(&[
        "https://zastavok.net/example/",
        "--limit",
        "0",
    ]),
    refuses("wallpaper maint crawl zastavok", 1, "net.unavailable")
        .with(&["https://zastavok.net/example/"]),
    refuses("wallpaper maint crawl zastavok", 2, "input.invalid")
        .with(&["https://example.invalid/example/"]),
    refuses("wallpaper maint crawl zastavok", 2, "input.invalid").with(&[
        "https://zastavok.net/example/",
        "--atleast",
        "huge",
    ]),
    refuses("wallpaper maint crawl zastavok", 2, "input.invalid")
        .with(&["https://zastavok.net/example/"])
        .on_clone(not_a_clone),
    gives("wallpaper maint pull", 0).on_clone(a_clone_with_a_query_that_asks_for_nothing),
    gives("wallpaper maint pull", 0)
        .with(&["--dry-run", "--limit", "0"])
        .on_clone(a_clone_with_a_query_nobody_answers),
    gives("wallpaper maint pull", 1).on_clone(a_clone_with_a_query_nobody_answers),
    refuses("wallpaper maint pull", 2, "input.invalid"),
    refuses("wallpaper maint pull", 2, "input.invalid")
        .with(&["--genre", "nothing"])
        .on_clone(a_clone_with_a_query_nobody_answers),
    refuses("wallpaper maint pull", 2, "input.invalid").on_clone(not_a_clone),
    gives("module list", 0),
    gives("module list", 0).on(a_module_is_installed),
    refuses("module list", 2, "input.invalid").with(&["everything"]),
    refuses("module list", 4, "module.config_invalid").on(a_modules_list_nobody_can_read),
    gives("module info", 0)
        .with(&["pkg.flatpak"])
        .on(a_module_is_installed),
    refuses("module info", 2, "input.invalid"),
    refuses("module info", 4, "module.config_invalid")
        .with(&["pkg.flatpak"])
        .on(a_modules_list_nobody_can_read),
    refuses("module info", 2, "module.not_installed").with(&["pkg.flatpak"]),
    gives("module enable", 0)
        .with(&["pkg.flatpak"])
        .on(a_module_is_installed)
        .as_user(),
    refuses("module enable", 1, "internal.error")
        .with(&["pkg.flatpak"])
        .on(a_module_is_installed)
        .as_user()
        .without_home(),
    refuses("module enable", 2, "input.invalid"),
    refuses("module enable", 2, "module.not_installed")
        .with(&["pkg.flatpak"])
        .as_user(),
    refuses("module enable", 3, "auth.required")
        .with(&["shell.fish"])
        .on(a_system_module_is_installed)
        .as_user(),
    gives("module disable", 0)
        .with(&["pkg.flatpak"])
        .on(a_user_module_is_enabled)
        .as_user(),
    refuses("module disable", 1, "module.protected")
        .with(&["fs.btrfs"])
        .on(the_filesystem_module_is_enabled),
    refuses("module disable", 2, "input.invalid"),
    refuses("module disable", 2, "module.not_installed")
        .with(&["pkg.flatpak"])
        .as_user(),
    refuses("module disable", 3, "auth.required")
        .with(&["shell.fish"])
        .on(a_system_module_is_installed_and_enabled)
        .as_user(),
    gives("adopt", 0).with(&["--dry-run"]).on(an_arch_machine),
    refuses("adopt", 1, "adopt.already_rachios")
        .with(&["--dry-run"])
        .on(already_rachios),
    refuses("adopt", 2, "input.invalid").with(&["--dry-run", "--undo"]),
    refuses("adopt", 3, "auth.required").as_user(),
    refuses("adopt", 3, "auth.required")
        .with(&["--undo"])
        .as_user(),
    refuses("adopt", 6, "adopt.nixos")
        .with(&["--dry-run"])
        .on(nixos),
    refuses("adopt", 6, "adopt.cachyos_waits")
        .with(&["--dry-run"])
        .on(cachyos),
    refuses("adopt", 6, "adopt.unsupported_distribution")
        .with(&["--dry-run"])
        .on(debian),
    refuses("adopt", 1, "adopt.step_failed").on(an_arch_machine),
    refuses("adopt", 1, "adopt.interrupted").on(an_arch_machine_that_was_adopted_in_part),
    refuses("adopt", 2, "input.invalid").with(&["--dry-run", "--repository", "/srv/repo"]),
    refuses("adopt", 1, "adopt.no_record")
        .with(&["--undo"])
        .on(an_arch_machine),
    refuses("adopt", 2, "input.invalid").with(&["--from-snapshot"]),
    refuses("adopt", 3, "auth.required")
        .with(&["--undo", "--from-snapshot"])
        .as_user(),
    gives("adopt", 0)
        .with(&["--undo"])
        .on(an_arch_machine_that_was_adopted_in_part),
    gives("adopt", 0)
        .with(&["--undo", "--from-snapshot"])
        .on(an_arch_machine_that_was_adopted_in_part),
    gives("ui effects", 0),
    gives("ui effects", 0).with(&["--set", "full"]),
    gives("ui effects", 0).with(&["--set", "none", "--dry-run"]),
    refuses("ui effects", 1, "internal.error").without_home(),
    refuses("ui effects", 2, "input.invalid").with(&["--set", "loud"]),
    refuses("ui effects", 4, "config.invalid").on(a_user_ui_file_the_schema_refuses),
    gives("ui tempo", 0),
    gives("ui tempo", 0).with(&["--set", "calm"]),
    gives("ui tempo", 0).with(&["--set", "quick", "--dry-run"]),
    refuses("ui tempo", 1, "internal.error").without_home(),
    refuses("ui tempo", 2, "input.invalid").with(&["--set", "fast"]),
    refuses("ui tempo", 4, "config.invalid").on(a_user_ui_file_the_schema_refuses),
    gives("ui theme-transition", 0),
    gives("ui theme-transition", 0).with(&["--set", "wipe"]),
    gives("ui theme-transition", 0).with(&["--set", "reveal", "--dry-run"]),
    refuses("ui theme-transition", 1, "internal.error").without_home(),
    refuses("ui theme-transition", 2, "input.invalid").with(&["--set", "spin"]),
    refuses("ui theme-transition", 4, "config.invalid").on(a_user_ui_file_the_schema_refuses),
    gives("theme build", 0).with(&["--tokens", DESIGN_TOKENS]),
    refuses("theme build", 1, "internal.error").with(&[
        "--tokens",
        DESIGN_TOKENS,
        "--out",
        UNDER_A_FILE,
    ]),
    refuses("theme build", 2, "input.invalid").with(&["--tokens", "no-such-tokens"]),
    gives("theme show", 0).on(a_base_theme),
    refuses("theme show", 1, "internal.error")
        .on(a_base_theme)
        .without_home(),
    refuses("theme show", 2, "input.invalid"),
    gives("i18n check", 0).with(&["--dir", SHELL_CATALOGS]),
    refuses("i18n check", 2, "input.invalid").with(&["--dir", "no-such-catalogs"]),
    gives("i18n build", 0).with(&["--dir", SHELL_CATALOGS, "--out", "catalogs", "--dry-run"]),
    refuses("i18n build", 1, "internal.error").with(&[
        "--dir",
        SHELL_CATALOGS,
        "--out",
        UNDER_A_FILE,
    ]),
    refuses("i18n build", 2, "input.invalid").with(&[
        "--dir",
        "no-such-catalogs",
        "--out",
        "catalogs",
    ]),
    gives("i18n show", 0),
    refuses("i18n show", 2, "input.invalid").with(&["--lang", "not a tag"]),
    gives("i18n list", 0),
    refuses("i18n list", 2, "input.invalid").with(&["everything"]),
    gives("i18n status", 0).with(&["--dir", SHELL_CATALOGS]),
    refuses("i18n status", 2, "input.invalid").with(&["everything"]),
    gives("locale set", 0).with(&["ru", "--session"]).as_user(),
    gives("locale set", 0).with(&["pt_BR.UTF-8", "--session", "--dry-run"]),
    refuses("locale set", 1, "internal.error")
        .with(&["ru", "--session"])
        .without_home(),
    refuses("locale set", 2, "input.invalid").with(&["C", "--session"]),
    refuses("locale set", 2, "input.invalid").with(&["ru"]),
    refuses("locale set", 4, "config.invalid")
        .with(&["ru", "--session"])
        .on(a_language_file_that_does_not_read),
    refuses("locale set", 6, "module.deferred").with(&["ru", "--system"]),
    gives("locale reset", 0).with(&["--session"]).as_user(),
    refuses("locale reset", 2, "input.invalid"),
    refuses("locale reset", 4, "config.invalid")
        .with(&["--session"])
        .on(a_language_file_that_does_not_read),
    refuses("locale reset", 6, "module.deferred").with(&["--system"]),
    gives("schema", 0).with(&["errors"]),
    gives("schema", 0).with(&["adopt"]),
    refuses("schema", 2, "input.invalid").with(&["nothing"]),
];

fn rachi(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(arguments)
        .env("LANG", "C")
        .env("LC_ALL", "C")
        .output()
        .expect("rachi starts")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("the output is UTF-8")
}

fn words(path: &str) -> Vec<&str> {
    path.split(' ').filter(|word| !word.is_empty()).collect()
}

/// The names under `Commands:` in the help of `path`, clap's own `help` left out.
fn children(path: &str) -> Vec<String> {
    let mut arguments = words(path);
    arguments.push("--help");
    let help = text(&rachi(&arguments).stdout);
    help.lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(|name| format!("{path} {name}").trim().to_owned())
        .collect()
}

struct Commands {
    /// What is run: `tx begin`.
    leaves: BTreeSet<String>,
    /// What only holds other commands: the binary itself, `tx`.
    groups: BTreeSet<String>,
}

fn commands() -> Commands {
    let mut found = Commands {
        leaves: BTreeSet::new(),
        groups: BTreeSet::new(),
    };
    let mut waiting = vec![String::new()];
    while let Some(path) = waiting.pop() {
        let below = children(&path);
        if below.is_empty() {
            found.leaves.insert(path);
        } else {
            found.groups.insert(path);
            waiting.extend(below);
        }
    }
    assert!(
        found.leaves.contains("state") && found.groups.contains(""),
        "the help of rachi no longer lists its commands the way this test reads them"
    );
    found
}

fn codes_of_the_table() -> BTreeMap<String, BTreeSet<u8>> {
    let mut codes: BTreeMap<String, BTreeSet<u8>> = BTreeMap::new();
    for row in TABLE {
        codes
            .entry(row.command.to_owned())
            .or_default()
            .insert(row.code);
    }
    codes
}

#[test]
fn the_table_has_every_subcommand_and_no_other() {
    let in_the_table: BTreeSet<String> = codes_of_the_table().into_keys().collect();
    assert_eq!(
        in_the_table,
        commands().leaves,
        "left: the commands of the table; right: the commands of the binary"
    );
}

#[test]
fn every_subcommand_has_a_row_for_success_and_one_for_invalid_input() {
    for (command, codes) in codes_of_the_table() {
        assert!(
            codes.contains(&0) && codes.contains(&2),
            "`{command}` has rows for {codes:?} only"
        );
    }
}

#[test]
fn every_row_exits_with_its_code_and_prints_one_document() {
    for row in TABLE {
        let sandbox = Sandbox::new();
        (row.system)(&sandbox);
        let output = row.run(&sandbox);
        let told = format!("`{}` {:?}", row.command, row.arguments);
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
fn every_code_of_the_contract_is_given_by_some_command() {
    let given: BTreeSet<u8> = TABLE.iter().map(|row| row.code).collect();
    let published: BTreeSet<u8> = ExitCode::ALL.iter().map(|code| code.as_u8()).collect();
    assert_eq!(given, published);
}

#[test]
fn an_unknown_value_is_code_2_and_a_known_one_the_system_lacks_is_code_6() {
    let sandbox = Sandbox::new();
    let unknown = assert_json_error(
        &sandbox.rachi(&["tx", "begin", "--who", "nobody"]),
        &catalog(),
        "input.invalid",
    );
    assert_eq!(unknown.error.code, ExitCode::InvalidInput);
    assert_eq!(unknown.error.details["value"], "nobody");
    assert_eq!(unknown.error.details["expected"], "user, agent, app");

    let lacking = assert_json_error(
        &sandbox.rachi(&["tx", "begin", "--home"]),
        &catalog(),
        "module.unsupported",
    );
    assert_eq!(lacking.error.code, ExitCode::Unsupported);
    assert_eq!(lacking.error.details["module"], "fs.mem");
}

#[test]
fn a_flag_nobody_knows_is_the_envelope_under_json_and_usage_without_it() {
    let found = commands();
    for path in found.leaves.iter().chain(&found.groups) {
        let mut arguments = words(path);
        arguments.push("--no-such-flag");

        let plain = rachi(&arguments);
        assert_eq!(plain.status.code(), Some(2), "`{path}`");
        assert_eq!(text(&plain.stdout), "", "`{path}`");
        let complaint = text(&plain.stderr);
        assert!(
            complaint.contains("--no-such-flag") && complaint.contains("Usage:"),
            "`{path}` told a person: {complaint}"
        );

        arguments.push("--json");
        let json = rachi(&arguments);
        let refusal = assert_json_error(&json, &catalog(), "input.invalid");
        assert_eq!(refusal.error.details["argument"], "--no-such-flag");
        assert_eq!(text(&json.stderr), "", "`{path}`");
    }
}

#[test]
fn a_group_without_its_subcommand_is_invalid_input() {
    for path in commands().groups {
        let mut arguments = words(&path);
        let plain = rachi(&arguments);
        assert_eq!(plain.status.code(), Some(2), "`{path}`");
        assert_eq!(text(&plain.stdout), "", "`{path}`");
        assert!(text(&plain.stderr).contains("Usage:"), "`{path}`");

        arguments.push("--json");
        let refusal = assert_json_error(&rachi(&arguments), &catalog(), "input.invalid");
        assert!(
            refusal.error.message.contains("subcommand"),
            "`{path}`: {}",
            refusal.error.message
        );
    }
}

#[test]
fn help_and_version_are_code_0_with_and_without_json() {
    let found = commands();
    let mut asked: Vec<Vec<&str>> = vec![vec!["--version"], vec!["help"]];
    for path in found.leaves.iter().chain(&found.groups) {
        let mut arguments = words(path);
        arguments.push("--help");
        asked.push(arguments);
    }
    for mut arguments in asked {
        for json in [false, true] {
            if json {
                arguments.insert(0, "--json");
            }
            let output = rachi(&arguments);
            assert_eq!(output.status.code(), Some(0), "{arguments:?}");
            assert!(!output.stdout.is_empty(), "{arguments:?}");
            assert_eq!(text(&output.stderr), "", "{arguments:?}");
        }
    }
}

#[test]
fn every_schema_is_one_document() {
    let help = text(&rachi(&["schema", "--help"]).stdout);
    let (_, listed) = help
        .split_once("[possible values: ")
        .expect("the help of `schema` lists its names");
    let (listed, _) = listed.split_once(']').expect("the list ends");
    let names: Vec<&str> = listed.split(", ").collect();
    assert!(names.contains(&"errors"), "{names:?}");
    for name in names {
        for arguments in [&["schema", name][..], &["schema", name, "--json"]] {
            assert_json_ok(&rachi(arguments), ExitCode::Ok);
        }
    }
}

/// The command a row of the README's table is about and the codes it lists.
fn readme_row(line: &str, known: &BTreeSet<String>) -> Option<(String, BTreeSet<u8>)> {
    let mut cells = line.strip_prefix("| `rachi ")?.split(" | ");
    let usage = cells.next()?;
    let command = known
        .iter()
        .filter(|command| usage.starts_with(command.as_str()))
        .max_by_key(|command| command.len())?;
    let codes = cells
        .nth(1)?
        .split(", ")
        .map(|code| code.trim().parse().expect("a code in the README"))
        .collect();
    Some((command.clone(), codes))
}

#[test]
fn the_readme_lists_the_codes_of_the_table() {
    let readme = include_str!("../README.md");
    let known = commands().leaves;
    let mut listed: BTreeMap<String, BTreeSet<u8>> = BTreeMap::new();
    for (command, codes) in readme.lines().filter_map(|line| readme_row(line, &known)) {
        let earlier = listed.insert(command.clone(), codes);
        assert!(earlier.is_none(), "`{command}` has two rows in the README");
    }
    assert_eq!(
        listed,
        codes_of_the_table(),
        "left: README.md; right: the table of this test"
    );
}
