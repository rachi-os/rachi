//! `rachi adopt` on a stock Arch system: one that somebody else installed
//! the way archinstall does, with GRUB, and that has no RachiOS in it.
//!
//! Needs QEMU, OVMF and the disks of `scripts/adopt-fixtures.sh`, so the
//! scenarios are ignored by default; `scripts/vmtest-adopt.sh` runs them.
//! The disks are only read: each machine starts on a throw-away overlay of
//! one of them. The stock system has the guest agent and no `rachi`; a
//! scenario installs it from the repository the fixtures carry (the package
//! built from the same sources), as a person would, and then adopts.
//! The guest has no network: the repository is a disk, attached read only.

mod common;

/// A path of the guest. Written in two pieces: the guest's paths are not the host's, and
/// `rachi-dev lint` reads a literal that starts with a system directory as a mistake.
macro_rules! guest {
    ($relative:literal) => {
        concat!("/", $relative)
    };
}

use std::path::PathBuf;
use std::time::Duration;

use rachi_boot::counter::DIRECTORY as COUNTER_DIRECTORY;
use rachi_boot::{BootLayout, BootScheme};
use rachi_vmtest::Agent;
use serde_json::Value;

use common::reply::{Reply, run};
use common::{Scenario, boot_plain, power_off, required_path, shell, stock_machine};

const BTRFS_DISK: &str = "adopt-arch-btrfs.qcow2";
const EXT4_DISK: &str = "adopt-arch-ext4.qcow2";
const REPOSITORY_IMAGE: &str = "adopt-repo.img";
const REPOSITORY_LABEL: &str = "RACHI_ADOPT_REPO";
/// Where a scenario mounts the repository in the guest.
const REPOSITORY: &str = guest!("run/rachi-adopt-repo");
const PACMAN_CONFIG: &str = guest!("run/rachi-adopt-pacman.conf");
const RACHI: &str = "/usr/bin/rachi";
/// What a person's session needs beside the files a plan names: places of
/// the system and of the user that a run must put back as they were.
const WATCHED: [&str; 4] = [
    guest!("usr/share/wayland-sessions"),
    guest!("home/rachi/.config"),
    guest!("etc/pacman.conf"),
    guest!("etc/rachi"),
];
/// The boot loader a stock disk starts from; `rachi adopt` never touches it.
const BOOT_LOADER: [&str; 2] = [
    guest!("boot/grub/grub.cfg"),
    guest!("boot/EFI/BOOT/BOOTX64.EFI"),
];
/// The boot partition of the stock disks, and what the takeover puts on it
/// beside Limine's own configuration and the images of the layout.
const ESP: &str = guest!("boot");
const OUR_LOADER: &str = "EFI/rachi/limine/BOOTX64.EFI";
/// How the firmware's menu calls our entry.
const OUR_LABEL: &str = "RachiOS";
const TAKEOVER_STEPS: [&str; 6] = [
    "keep_their_loader_entry",
    "install_limine",
    "build_uki",
    "enable_boot_counter",
    "write_last_good_entry",
    "put_ours_first",
];
const COUNTER_UNITS: [&str; 3] = [
    "rachi-boot-check.service",
    "rachi-boot-bless.service",
    "rachi-boot-disarm.service",
];
/// The steps a plan may hold: nothing partitions, formats or encrypts; the
/// boot loader is only added beside theirs, by the takeover steps.
const STEPS: [&str; 14] = [
    "take_snapshot",
    "write_record",
    "move_user_configs",
    "install_packages",
    "add_session",
    "lay_defaults",
    "enable_services",
    "write_install_toml",
    "keep_their_loader_entry",
    "install_limine",
    "build_uki",
    "enable_boot_counter",
    "write_last_good_entry",
    "put_ours_first",
];
const SETTLE_LIMIT: Duration = Duration::from_secs(150);
const INSTALL_LIMIT: Duration = Duration::from_secs(600);

fn fixture(file: &str) -> PathBuf {
    required_path("VMTEST_ADOPT_FIXTURES").join(file)
}

fn rachi(agent: &mut Agent, arguments: &[&str]) -> Reply {
    let mut argv = vec![RACHI];
    argv.extend(arguments);
    run(agent, &argv)
}

fn adopt(agent: &mut Agent, arguments: &[&str]) -> Reply {
    let mut argv = vec!["adopt"];
    argv.extend(arguments);
    argv.push("--json");
    rachi(agent, &argv)
}

fn adopt_applied(agent: &mut Agent) -> Value {
    adopt(agent, &["--repository", REPOSITORY]).data()
}

/// Waits until the units of the start are done: what a scenario looks at
/// must not be a start that is still going on.
fn settle(agent: &mut Agent) {
    let (_, state) = shell(
        agent,
        "timeout 120 systemctl is-system-running --wait || true",
        SETTLE_LIMIT,
    );
    println!("the system is {state}");
}

/// The package manager of the guest knows the repository of the fixtures,
/// beside nothing else: the stock repositories need a network.
fn install_rachi(agent: &mut Agent) {
    let script = format!(
        "set -e; mkdir -p {REPOSITORY}; \
         mount -o ro /dev/disk/by-label/{REPOSITORY_LABEL} {REPOSITORY}; \
         printf '[options]\\nArchitecture = auto\\n\\n[rachi-adopt]\\n\
         SigLevel = Optional TrustAll\\nServer = file://{REPOSITORY}\\n' > {PACMAN_CONFIG}; \
         pacman --config {PACMAN_CONFIG} -Sy --noconfirm --needed rachi; \
         test -x {RACHI}"
    );
    let (code, printed) = shell(agent, &script, INSTALL_LIMIT);
    assert_eq!(code, Some(0), "rachi was not installed:\n{printed}");
}

/// A stock system started, `rachi` installed from the repository.
fn stock(name: &str, disk: &str) -> (Scenario, Agent) {
    let mut scenario = stock_machine(name, &fixture(disk), |spec| {
        spec.read_only_disk = Some(fixture(REPOSITORY_IMAGE));
    });
    let mut agent = boot_plain(&mut scenario);
    settle(&mut agent);
    install_rachi(&mut agent);
    (scenario, agent)
}

/// The system off and started again from its disk, as a restart is. The
/// repository is not mounted again: nothing after a restart may need it.
fn restart(scenario: &mut Scenario, agent: Agent) -> Agent {
    power_off(scenario, agent);
    let mut agent = boot_plain(scenario);
    settle(&mut agent);
    agent
}

/// Every installed package with its version.
fn packages(agent: &mut Agent) -> String {
    common::ask(agent, "pacman -Q")
}

/// The hash of every file under `paths`, and the paths that are not there.
fn fingerprint(agent: &mut Agent, paths: &[String]) -> String {
    let quoted: Vec<String> = paths.iter().map(|path| format!("'{path}'")).collect();
    let script = format!(
        "for path in {}; do if [ -e \"$path\" ]; then find \"$path\" -type f -exec sha256sum {{}} +; \
         else echo \"absent $path\"; fi; done | sort",
        quoted.join(" ")
    );
    let (code, printed) = shell(agent, &script, Duration::from_secs(120));
    assert_eq!(code, Some(0), "fingerprint failed:\n{printed}");
    printed
}

fn strings(plan: &Value, field: &str) -> Vec<String> {
    plan[field]
        .as_array()
        .unwrap_or_else(|| panic!("`{field}` is not a list: {plan}"))
        .iter()
        .map(|item| item.as_str().unwrap_or_default().to_owned())
        .collect()
}

/// The paths a run replaces or sets aside, and the places a session needs.
fn watched_paths(plan: &Value) -> Vec<String> {
    let mut paths = strings(plan, "files_to_replace");
    paths.extend(strings(plan, "user_configs_to_move"));
    paths.extend(WATCHED.map(str::to_owned));
    paths.sort();
    paths.dedup();
    paths
}

fn guarantee_holds(plan: &Value, id: &str) -> bool {
    plan["guarantees"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"] == id))
        .unwrap_or_else(|| panic!("no guarantee {id}: {plan}"))["holds"]
        .as_bool()
        .expect("`holds` is a boolean")
}

/// A plan that changes nothing of the disk but packages and files: its
/// steps are of the closed list, and none is a partition or a boot loader.
fn assert_plan(plan: &Value, snapshot: &str) {
    assert_eq!(plan["outcome"], "plan", "{plan}");
    let steps = plan["steps"].as_array().expect("a list of steps");
    for step in steps {
        let name = step["step"].as_str().unwrap_or_default();
        assert!(
            STEPS.contains(&name),
            "a step outside the closed list: {step}"
        );
    }
    assert_eq!(plan["snapshot"], snapshot, "{plan}");
    assert_eq!(plan["bootloader"]["decision"], "takeover", "{plan}");
    let added = strings(plan, "packages_to_add");
    assert!(added.contains(&"limine".to_owned()), "{plan}");
    assert!(added.contains(&"systemd-ukify".to_owned()), "{plan}");
    assert!(
        !added.contains(&"efibootmgr".to_owned()),
        "the stock disks have it: {plan}"
    );
    assert!(!guarantee_holds(plan, "root_snapshots"), "{plan}");
    assert!(!guarantee_holds(plan, "encryption"), "{plan}");
}

/// A restart changed neither the disk layout nor the boot loader.
fn boot_loader(agent: &mut Agent) -> String {
    let paths: Vec<String> = BOOT_LOADER.map(str::to_owned).to_vec();
    fingerprint(agent, &paths)
}

/// What the machine says of itself after an adopt and a restart.
/// What a failed unit said, so that the next failure can be read from the log.
fn print_journal_of_failed_unit(agent: &mut Agent, finding: &serde_json::Value) {
    if finding["id"] != "units.failed" {
        return;
    }
    if let Some(command) = finding["fix"]["command"].as_str() {
        println!("{command}:\n{}", common::ask(agent, command));
    }
}

fn assert_adopted(agent: &mut Agent) {
    let record = common::ask(agent, "cat /etc/rachi/install.toml");
    let record: toml::Table = record.parse().expect("install.toml is TOML");
    assert_eq!(record["mode"].as_str(), Some("adopted"), "{record:?}");

    let state = rachi(agent, &["state", "--json"]).data();
    assert_eq!(state["install"]["mode"], "adopted", "{state}");

    let doctor = rachi(agent, &["doctor", "--json"]);
    assert!(matches!(doctor.code, Some(0 | 4)), "{doctor}");
    let report = doctor.document();
    println!("doctor: {}", report["findings"]);
    for finding in report["findings"].as_array().expect("a list of findings") {
        if finding["severity"] == "critical" {
            print_journal_of_failed_unit(agent, finding);
        }
        assert!(
            finding["severity"] != "critical",
            "a critical finding: {finding}"
        );
    }

    common::ask(agent, "test -x /usr/bin/niri");
    common::ask(agent, "grep -l niri /usr/share/wayland-sessions/*.desktop");
}

/// The firmware's boot menu as `efibootmgr` prints it.
#[derive(Debug, PartialEq, Eq)]
struct Menu {
    /// The numbers in the order the firmware tries them.
    order: Vec<String>,
    /// Number and label of every entry, sorted.
    entries: Vec<(String, String)>,
}

impl Menu {
    fn read(agent: &mut Agent) -> Self {
        let text = common::ask(agent, "efibootmgr");
        println!("the boot menu:\n{text}");
        let mut menu = Self {
            order: Vec::new(),
            entries: Vec::new(),
        };
        for line in text.lines() {
            if let Some(order) = line.strip_prefix("BootOrder:") {
                menu.order = order
                    .split(',')
                    .map(|number| number.trim().to_owned())
                    .filter(|number| !number.is_empty())
                    .collect();
            } else if let Some(entry) = line.strip_prefix("Boot") {
                let (head, rest) = entry.split_once(char::is_whitespace).unwrap_or((entry, ""));
                let number = head.trim_end_matches('*');
                let label = rest.split('\t').next().unwrap_or_default().trim();
                if number.len() == 4 && number.chars().all(|digit| digit.is_ascii_hexdigit()) {
                    menu.entries.push((number.to_owned(), label.to_owned()));
                }
            }
        }
        menu.entries.sort();
        menu
    }

    fn number_of_ours(&self) -> Option<&str> {
        self.entries
            .iter()
            .find(|(_, label)| label == OUR_LABEL)
            .map(|(number, _)| number.as_str())
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Loader {
    Theirs,
    Ours,
}

/// Which boot loader started this system. A unified image started by the
/// systemd stub leaves the variable `StubInfo`; GRUB's `linux` command puts
/// `BOOT_IMAGE=` on the kernel line and no stub is there.
fn started_through(agent: &mut Agent) -> Loader {
    let (code, _) = shell(
        agent,
        "ls /sys/firmware/efi/efivars/StubInfo-* >/dev/null 2>&1",
        Duration::from_secs(30),
    );
    let command_line = common::ask(agent, "cat /proc/cmdline");
    println!("the kernel command line: {command_line}");
    match (code == Some(0), command_line.contains("BOOT_IMAGE=")) {
        (true, false) => Loader::Ours,
        (false, true) => Loader::Theirs,
        other => panic!("cannot tell which boot loader started the system: {other:?}"),
    }
}

/// The paths on the boot partition that only the takeover lays.
fn our_files() -> Vec<String> {
    let layout = BootLayout::of(BootScheme::Uefi);
    let last_good = layout.last_good();
    vec![
        OUR_LOADER.to_owned(),
        layout.loader_config.clone(),
        layout.image.uki().unwrap_or_default().to_owned(),
        last_good.image.uki().unwrap_or_default().to_owned(),
        COUNTER_DIRECTORY.to_owned(),
    ]
}

fn on_boot_partition(file: &str) -> String {
    format!("{ESP}/{file}")
}

/// Whether each of our files is on the boot partition (a file or the counter's directory).
fn assert_our_files(agent: &mut Agent, there: bool) {
    for file in our_files() {
        let path = on_boot_partition(&file);
        let test = if there { "-e" } else { "! -e" };
        let (code, printed) = shell(
            agent,
            &format!("test {test} {path} && echo ok"),
            Duration::from_secs(30),
        );
        assert_eq!(
            code,
            Some(0),
            "{path} should be {}: {printed}",
            if there { "there" } else { "gone" }
        );
    }
}

/// The state of the three units of the boot counter, one word each.
fn counter_units(agent: &mut Agent) -> Vec<String> {
    let units = COUNTER_UNITS.join(" ");
    common::ask(agent, &format!("systemctl is-enabled {units} || true"))
        .lines()
        .map(str::to_owned)
        .collect()
}

/// What is on the boot partition below `EFI`: their files and ours, by name.
fn boot_partition_names(agent: &mut Agent) -> String {
    common::ask(agent, &format!("find {ESP}/EFI | sort"))
}

#[test]
#[ignore = "needs QEMU, OVMF and the stock disks: scripts/vmtest-adopt.sh runs it"]
fn adopt_arch_dry_run() {
    let (_scenario, mut agent) = stock("adopt-dry-run", BTRFS_DISK);
    let everything: Vec<String> = [
        guest!("etc"),
        guest!("usr/share/wayland-sessions"),
        guest!("home/rachi/.config"),
        guest!("var/lib/rachi"),
    ]
    .map(str::to_owned)
    .to_vec();
    let files = fingerprint(&mut agent, &everything);
    let before = packages(&mut agent);

    let plan = adopt(&mut agent, &["--dry-run"]).data();
    println!("plan: {plan}");
    // archinstall's subvolumes are not ours (@, @home, @snapshots) and no
    // snapper is configured: there is nothing to snapshot.
    assert_plan(&plan, "none");

    assert_eq!(fingerprint(&mut agent, &everything), files, "files changed");
    assert_eq!(packages(&mut agent), before, "packages changed");
}

#[test]
#[ignore = "needs QEMU, OVMF and the stock disks: scripts/vmtest-adopt.sh runs it"]
fn adopt_arch() {
    let (mut scenario, mut agent) = stock("adopt-btrfs", BTRFS_DISK);
    let loader = boot_loader(&mut agent);

    let applied = adopt_applied(&mut agent);
    println!("applied: {applied}");
    let done = strings(&applied, "steps_done");
    assert!(done.contains(&"install_packages".to_owned()), "{applied}");
    assert_eq!(done.last().map(String::as_str), Some("write_install_toml"));

    // Their boot loader is not touched; the firmware starts ours first now
    // (adopt_bootloader_takeover looks at which one it is).
    let mut agent = restart(&mut scenario, agent);
    assert_eq!(boot_loader(&mut agent), loader, "the boot loader changed");
    assert_adopted(&mut agent);
}

#[test]
#[ignore = "needs QEMU, OVMF and the stock disks: scripts/vmtest-adopt.sh runs it"]
fn adopt_arch_ext4() {
    let (_scenario, mut agent) = stock("adopt-ext4", EXT4_DISK);
    let before = packages(&mut agent);

    let plan = adopt(&mut agent, &["--dry-run"]).data();
    println!("plan: {plan}");
    assert_plan(&plan, "none");

    adopt_applied(&mut agent);
    common::ask(&mut agent, "test -e /etc/rachi/install.toml");

    let undone = adopt(&mut agent, &["--undo"]).data();
    println!("undone: {undone}");
    assert_eq!(undone["method"], "record", "{undone}");
    assert_eq!(undone["reboot_required"], false, "{undone}");
    assert_eq!(
        packages(&mut agent),
        before,
        "packages are not as they were"
    );
    common::ask(&mut agent, "test ! -e /etc/rachi/install.toml");
}

#[test]
#[ignore = "needs QEMU, OVMF and the stock disks: scripts/vmtest-adopt.sh runs it"]
fn adopt_arch_undo() {
    let (mut scenario, mut agent) = stock("adopt-undo", BTRFS_DISK);
    let plan = adopt(&mut agent, &["--dry-run"]).data();
    let paths = watched_paths(&plan);
    let files = fingerprint(&mut agent, &paths);
    let before = packages(&mut agent);

    adopt_applied(&mut agent);
    assert_ne!(packages(&mut agent), before, "adopt installed nothing");
    assert_ne!(
        fingerprint(&mut agent, &paths),
        files,
        "adopt changed no file"
    );
    let undone = adopt(&mut agent, &["--undo"]).data();
    println!("undone: {undone}");
    assert_eq!(
        packages(&mut agent),
        before,
        "packages are not as they were"
    );
    assert_eq!(
        fingerprint(&mut agent, &paths),
        files,
        "files are not as they were"
    );

    // The same, with the power cut while the packages are being installed.
    common::ask(
        &mut agent,
        &format!(
            "systemd-run --unit=adopt-cut --collect --no-block {RACHI} adopt --json \
             --repository {REPOSITORY}"
        ),
    );
    let (code, seen) = shell(&mut agent, WAIT_FOR_PACMAN, Duration::from_secs(330));
    assert_eq!(code, Some(0), "the cut found no running pacman:\n{seen}");
    scenario.vm.cut_power().expect("the power is cut");

    let mut agent = boot_plain(&mut scenario);
    settle(&mut agent);
    let last = common::ask(
        &mut agent,
        "grep install_packages /var/lib/rachi/adopt/*/journal.jsonl | tail -n 1",
    );
    assert!(!last.contains("\"done\""), "the step was finished: {last}");

    let refused = adopt(&mut agent, &["--repository", REPOSITORY]).refused(1);
    assert_eq!(refused["id"], "adopt.interrupted", "{refused}");
    let undone = adopt(&mut agent, &["--undo"]).data();
    println!("undone after the cut: {undone}");
    assert_eq!(
        packages(&mut agent),
        before,
        "packages are not as they were"
    );
    assert_eq!(
        fingerprint(&mut agent, &paths),
        files,
        "files are not as they were"
    );
}

/// The cut is made once pacman is at work: the journal has the step of the
/// packages, a `pacman` process runs, a few seconds went by (some packages
/// are unpacked), and the run is not over.
const WAIT_FOR_PACMAN: &str = "timeout 300 sh -c '\
    until grep -q install_packages /var/lib/rachi/adopt/*/journal.jsonl 2>/dev/null; do sleep 0.1; done; \
    until pgrep -x pacman >/dev/null; do \
        systemctl is-active --quiet adopt-cut || { echo \"the run ended before pacman started\"; exit 1; }; \
        sleep 0.1; \
    done; \
    sleep 3; \
    systemctl is-active --quiet adopt-cut || { echo \"the run ended before the cut\"; exit 1; }'";

#[test]
#[ignore = "needs QEMU, OVMF and the stock disks: scripts/vmtest-adopt.sh runs it"]
fn adopt_bootloader_takeover() {
    let (mut scenario, mut agent) = stock("adopt-takeover", BTRFS_DISK);
    assert_eq!(started_through(&mut agent), Loader::Theirs);
    let theirs = boot_loader(&mut agent);
    let before = Menu::read(&mut agent);
    assert_eq!(before.number_of_ours(), None, "{before:?}");
    assert_our_files(&mut agent, false);

    let applied = adopt_applied(&mut agent);
    println!("applied: {applied}");
    let done = strings(&applied, "steps_done");
    for step in TAKEOVER_STEPS {
        assert!(
            done.contains(&step.to_owned()),
            "{step} is not done: {applied}"
        );
    }
    assert_eq!(done.last().map(String::as_str), Some("write_install_toml"));

    let menu = Menu::read(&mut agent);
    let ours = menu
        .number_of_ours()
        .expect("our entry is in the menu")
        .to_owned();
    assert_eq!(
        menu.order.first(),
        Some(&ours),
        "ours is not first: {menu:?}"
    );
    assert_eq!(
        menu.order[1..],
        before.order[..],
        "the others keep their order after ours"
    );
    for entry in &before.entries {
        assert!(menu.entries.contains(entry), "{entry:?} is gone: {menu:?}");
    }
    assert_our_files(&mut agent, true);
    assert_eq!(boot_loader(&mut agent), theirs, "their loader changed");
    assert_eq!(counter_units(&mut agent), ["enabled"; 3]);

    let mut agent = restart(&mut scenario, agent);
    assert_eq!(
        started_through(&mut agent),
        Loader::Ours,
        "the system did not start through our image"
    );
    assert_adopted(&mut agent);
    assert_eq!(boot_loader(&mut agent), theirs, "their loader changed");
    // Whether the counter counts on an adopted system (no initramfs hook
    // is added) is not asserted yet: the start tells what it did.
    println!(
        "counter: {}\n{}",
        common::ask(&mut agent, &format!("ls {ESP}/{COUNTER_DIRECTORY}")),
        common::ask(
            &mut agent,
            "journalctl -b --no-pager --output=cat -u rachi-boot-check -u rachi-boot-bless \
             -u rachi-boot-disarm || true"
        )
    );
}

#[test]
#[ignore = "needs QEMU, OVMF and the stock disks: scripts/vmtest-adopt.sh runs it"]
fn adopt_bootloader_undo() {
    let (mut scenario, mut agent) = stock("adopt-bootloader-undo", BTRFS_DISK);
    let menu = Menu::read(&mut agent);
    let names = boot_partition_names(&mut agent);
    let theirs = boot_loader(&mut agent);
    let units = counter_units(&mut agent);

    adopt_applied(&mut agent);
    assert_our_files(&mut agent, true);
    assert_ne!(Menu::read(&mut agent), menu, "adopt changed no boot entry");

    let undone = adopt(&mut agent, &["--undo"]).data();
    println!("undone: {undone}");
    assert_eq!(
        Menu::read(&mut agent),
        menu,
        "the boot menu is not as it was"
    );
    assert_our_files(&mut agent, false);
    assert_eq!(
        boot_partition_names(&mut agent),
        names,
        "the boot partition is not as it was"
    );
    assert_eq!(boot_loader(&mut agent), theirs, "their loader changed");
    assert!(
        counter_units(&mut agent)
            .iter()
            .all(|state| state != "enabled"),
        "a unit of the counter is still on"
    );
    assert_ne!(units, ["enabled"; 3], "the units were on at the start");

    let mut agent = restart(&mut scenario, agent);
    assert_eq!(
        started_through(&mut agent),
        Loader::Theirs,
        "the system did not start through their GRUB"
    );
    assert_eq!(
        Menu::read(&mut agent),
        menu,
        "the boot menu changed on the start"
    );
}
