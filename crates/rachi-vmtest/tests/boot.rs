//! The boot counter on an installed system: starts that are confirmed, a
//! system that does not come up, and the snapshot that takes its place.
//!
//! Needs a test image, QEMU, OVMF and the programs built from the working
//! copy, so the scenarios are ignored by default; `scripts/vmtest-boot.sh`
//! runs them. An image older than the `rachi` package installs a system
//! without the counter: the scenario then does what the installer does now.

mod common;

use std::time::Duration;

use rachi_boot::limine::{self, EntryBoot};
use rachi_boot::{BootLayout, BootScheme};
use rachi_vmtest::Agent;
use serde_json::{Value, json};

use common::files::place;
use common::reply::run;
use common::{
    QUESTIONS, Scenario, agent_of, ask, boot, firmware, installed_machine, power_off, shell,
    start_to_prompt, unlock,
};

const PROGRAMS: [&str; 2] = ["rachi", "rachi-snapboot"];
const TRIES: u32 = 3;
/// A login that ends at once, whatever starts it; below the root.
const BROKEN_LOGIN: &str = "etc/systemd/system/greetd.service.d/broken.conf";

fn boot_partition() -> &'static str {
    if firmware().is_uefi() {
        "/efi"
    } else {
        "/boot"
    }
}

/// The names in the directory of the counter.
fn counter(agent: &mut Agent) -> String {
    ask(
        agent,
        &format!("ls {}/EFI/rachi/bootcount", boot_partition()),
    )
}

fn current(left: u32) -> String {
    format!("current+{left}")
}

/// What the units of this start said.
fn told(agent: &mut Agent) -> String {
    ask(
        agent,
        "journalctl -b --no-pager --output=cat -u rachi-snapboot -u rachi-boot-check \
            -u rachi-boot-bless -u rachi-boot-disarm",
    )
}

/// Waits until the start is confirmed or the confirmation has failed.
fn settled(agent: &mut Agent) -> String {
    let (_, state) = shell(
        agent,
        "timeout 200 systemctl is-system-running --wait; \
         systemctl is-active rachi-boot-bless.service",
        Duration::from_secs(240),
    );
    println!("{state}\n{}", told(agent));
    state.lines().last().unwrap_or_default().to_owned()
}

fn flag(agent: &mut Agent) -> Option<Value> {
    let (code, text) = shell(agent, "cat /run/rachi/snapboot", Duration::from_secs(60));
    (code == Some(0)).then(|| serde_json::from_str(&text).expect("the flag is JSON"))
}

/// The number of the newest snapshot with the mark of a good system.
fn last_good(agent: &mut Agent) -> u64 {
    let listed = ask(agent, "snapper --jsonout --config root list");
    let listed: Value = serde_json::from_str(&listed).expect("the list is JSON");
    listed["root"]
        .as_array()
        .expect("the snapshots of the root")
        .iter()
        .filter(|snapshot| snapshot["userdata"]["rachi-good"] == json!("true"))
        .filter_map(|snapshot| snapshot["number"].as_u64())
        .max()
        .expect("a good snapshot")
}

fn root_kind(agent: &mut Agent) -> String {
    ask(agent, "findmnt --noheadings --output FSTYPE /")
}

/// The installed system with the programs of the working copy in it, started
/// once more since.
fn counted_machine() -> (Scenario, Agent) {
    let mut scenario = installed_machine("boot", |spec| spec.qemu.watchdog = true, |_, _| {});
    let mut agent = boot(&mut scenario);
    place(&mut agent, &PROGRAMS);
    let (code, printed) = shell(
        &mut agent,
        "timeout 200 systemctl is-system-running --wait; set -e; \
         grep -q rachi-snapboot /etc/mkinitcpio.conf.d/rachios.conf || \
            sed -i 's/sd-encrypt/sd-encrypt rachi-snapboot/' /etc/mkinitcpio.conf.d/rachios.conf; \
         systemctl daemon-reload; \
         systemctl enable rachi-boot-check rachi-boot-bless rachi-boot-disarm; \
         mkinitcpio -P",
        Duration::from_secs(300),
    );
    println!("{printed}");
    assert_eq!(code, Some(0), "the initramfs was not built");
    let agent = restart(&mut scenario, agent);
    (scenario, agent)
}

fn restart(scenario: &mut Scenario, agent: Agent) -> Agent {
    power_off(scenario, agent);
    boot(scenario)
}

/// Breaks the login, starts the system in vain the full number of times and
/// once more: it runs from the last good snapshot then.
fn fall_back(scenario: &mut Scenario, mut agent: Agent) -> Agent {
    ask(
        &mut agent,
        &format!(
            "mkdir -p $(dirname /{BROKEN_LOGIN}); \
             printf '[Service]\\nExecStart=\\nExecStart=/usr/bin/false\\n' > /{BROKEN_LOGIN}; \
             echo left-in-the-broken-system > /etc/only-in-the-root"
        ),
    );
    for left in (0..TRIES).rev() {
        agent = restart(scenario, agent);
        assert_ne!(settled(&mut agent), "active", "nobody can log in");
        assert_eq!(counter(&mut agent), current(left));
        assert_eq!(flag(&mut agent), None, "still the usual root");
    }

    agent = restart(scenario, agent);
    settled(&mut agent);
    agent
}

#[test]
#[ignore = "installs a system in a VM"]
fn bootcount_fallback() {
    let (mut scenario, mut agent) = counted_machine();
    assert_eq!(settled(&mut agent), "active", "a sound start is confirmed");
    assert_eq!(counter(&mut agent), current(TRIES));
    assert_eq!(flag(&mut agent), None);
    let good = last_good(&mut agent);

    agent = fall_back(&mut scenario, agent);
    assert_eq!(
        flag(&mut agent),
        Some(json!({"snapshot": good, "reason": "bootcount"}))
    );
    assert_eq!(root_kind(&mut agent), "overlay");
    ask(
        &mut agent,
        &format!("test ! -e /{BROKEN_LOGIN}; test ! -e /etc/only-in-the-root"),
    );
    ask(&mut agent, "systemctl is-active greetd.service");
    assert_eq!(
        ask(&mut agent, "systemctl --failed --no-legend --plain"),
        "",
        "the system in the snapshot is whole"
    );
    assert_eq!(counter(&mut agent), current(0), "nothing is confirmed");
    ask(&mut agent, "echo gone-after-the-restart > /etc/in-memory");

    // A person mends the root and puts the counter back.
    ask(
        &mut agent,
        &format!(
            "set -e; mkdir -p /run/top; \
             mount -o subvolid=5 $(findmnt --noheadings --nofsroot --output SOURCE /home) /run/top; \
             test ! -e /run/top/@/etc/in-memory; rm /run/top/@/{BROKEN_LOGIN}; umount /run/top"
        ),
    );
    let cancelled = run(&mut agent, &["/usr/bin/rachi", "snap", "cancel", "--json"]).data();
    assert_eq!(cancelled["changed"], true);
    agent = restart(&mut scenario, agent);
    assert_eq!(settled(&mut agent), "active");
    assert_eq!(flag(&mut agent), None);
    assert_eq!(root_kind(&mut agent), "btrfs");
    assert_eq!(
        ask(&mut agent, "cat /etc/only-in-the-root"),
        "left-in-the-broken-system"
    );
    assert_eq!(counter(&mut agent), current(TRIES));
    power_off(&mut scenario, agent);
}

/// A start that hangs before anybody can log in ends in a reset, and it was
/// counted.
#[test]
#[ignore = "installs a system in a VM"]
fn bootcount_hung_boot() {
    let (mut scenario, mut agent) = counted_machine();
    assert_eq!(settled(&mut agent), "active");
    assert!(told(&mut agent).contains("180 seconds before a reset"));
    assert_eq!(
        ask(&mut agent, "cat /sys/class/watchdog/watchdog0/state"),
        "inactive",
        "the deadline is gone once people can log in"
    );
    ask(
        &mut agent,
        "set -e; touch /etc/hang-once; \
         printf '%s\\n' '[Unit]' 'DefaultDependencies=no' 'ConditionPathExists=/etc/hang-once' \
            'After=systemd-remount-fs.service' 'Before=sysinit.target' \
            '[Service]' 'Type=oneshot' 'TimeoutStartSec=infinity' \
            'ExecStart=/usr/bin/sh -c \"rm /etc/hang-once; sync; exec sleep infinity\"' \
            '[Install]' 'WantedBy=sysinit.target' > /etc/systemd/system/hang-once.service; \
         systemctl daemon-reload; systemctl enable hang-once.service",
    );
    power_off(&mut scenario, agent);
    start_to_prompt(&mut scenario);
    unlock(scenario.vm.as_mut(), QUESTIONS);
    scenario
        .vm
        .wait_off(Duration::from_secs(240))
        .expect("the watchdog resets a start that hangs");

    let mut agent = boot(&mut scenario);
    assert_eq!(settled(&mut agent), "active");
    let told = told(&mut agent);
    assert!(
        told.contains("unconfirmed starts left after this one: 1"),
        "the start that hung was not counted:\n{told}"
    );
    assert_eq!(counter(&mut agent), current(TRIES));
    power_off(&mut scenario, agent);
}

/// A system that comes back from the disk was not started anew.
#[test]
#[ignore = "installs a system in a VM"]
fn bootcount_resume_not_counted() {
    let (mut scenario, mut agent) = counted_machine();
    assert_eq!(settled(&mut agent), "active");
    let boot_id = "cat /proc/sys/kernel/random/boot_id";
    let before = ask(&mut agent, boot_id);
    for _ in 0..TRIES + 1 {
        ask(
            &mut agent,
            "systemd-run --quiet --on-active=3 systemctl hibernate",
        );
        drop(agent);
        scenario
            .vm
            .wait_off(Duration::from_secs(180))
            .expect("the machine powers off once the memory is on the disk");
        start_to_prompt(&mut scenario);
        unlock(scenario.vm.as_mut(), QUESTIONS);
        agent = agent_of(scenario.vm.as_mut(), "the resumed system");
        assert_eq!(ask(&mut agent, boot_id), before, "started anew");
        // What the running system remembers of the partition is not asked.
        let partition = boot_partition();
        ask(
            &mut agent,
            &format!(
                "umount {partition}; systemctl start $(systemd-escape --path --suffix=mount {partition})"
            ),
        );
        assert_eq!(counter(&mut agent), current(TRIES));
        assert_eq!(flag(&mut agent), None);
    }
    agent = restart(&mut scenario, agent);
    assert_eq!(settled(&mut agent), "active");
    assert_eq!(counter(&mut agent), current(TRIES));
    power_off(&mut scenario, agent);
}

/// A system started from a snapshot does not sleep on the disk: its memory
/// would come back over another root.
#[test]
#[ignore = "installs a system in a VM"]
fn disk_hibernate_from_snapshot_denied() {
    let (mut scenario, mut agent) = counted_machine();
    assert_eq!(settled(&mut agent), "active");
    agent = fall_back(&mut scenario, agent);
    let boot_id = "cat /proc/sys/kernel/random/boot_id";
    let before = ask(&mut agent, boot_id);
    let (code, printed) = shell(
        &mut agent,
        "systemctl hibernate; sleep 20; \
         journalctl -b --no-pager --output=cat -u systemd-hibernate.service",
        Duration::from_secs(120),
    );
    println!("{printed}");
    assert_eq!(code, Some(0));
    assert!(
        printed.contains("hibernation refused: the system runs from a snapshot"),
        "the reason is not in the journal"
    );
    assert_eq!(ask(&mut agent, boot_id), before, "the machine slept");
    assert_eq!(root_kind(&mut agent), "overlay");
    power_off(&mut scenario, agent);
}

/// The way forward from a snapshot: it becomes the usual system, and the one
/// that did not come up is kept beside it.
#[test]
#[ignore = "installs a system in a VM"]
fn snapshot_confirm_rollback() {
    let (mut scenario, mut agent) = counted_machine();
    assert_eq!(settled(&mut agent), "active");
    let good = last_good(&mut agent);
    agent = fall_back(&mut scenario, agent);
    let id = format!("root/{good}");
    let listed = run(&mut agent, &["/usr/bin/rachi", "snap", "list", "--json"]).data();
    assert_eq!(listed["started_from"]["reason"], "bootcount", "{listed}");

    let (code, printed) = shell(
        &mut agent,
        "/usr/bin/rachi snap confirm --json",
        Duration::from_secs(300),
    );
    println!("{printed}");
    assert_eq!(code, Some(0), "the snapshot was not confirmed");
    let confirmed: Value = serde_json::from_str(&printed).expect("one JSON document");
    assert_eq!(confirmed["snapshot"], json!(id));
    assert_eq!(counter(&mut agent), current(TRIES));

    agent = restart(&mut scenario, agent);
    assert_eq!(settled(&mut agent), "active");
    assert_eq!(flag(&mut agent), None);
    assert_eq!(
        ask(
            &mut agent,
            "findmnt --noheadings --output FSTYPE,FSROOT / | xargs"
        ),
        "btrfs /@"
    );
    ask(
        &mut agent,
        &format!(
            "set -e; test ! -e /{BROKEN_LOGIN}; test ! -e /etc/only-in-the-root; \
             btrfs subvolume list / | grep -q ' path @backup-'; \
             test -z \"$(systemctl --failed --no-legend --plain)\""
        ),
    );
    power_off(&mut scenario, agent);
}

fn layout() -> BootLayout {
    BootLayout::of(if firmware().is_uefi() {
        BootScheme::Uefi
    } else {
        BootScheme::Bios
    })
}

fn on_partition(file: &str) -> String {
    format!("{}/{file}", boot_partition())
}

/// Gives the menu its second entry where the installer did not.
fn add_last_good_entry(agent: &mut Agent) {
    let layout = layout();
    let main = on_partition(&layout.loader_config);
    let text = agent.read_file(&main).expect("the configuration is there");
    let mut config = limine::parse(&String::from_utf8_lossy(&text)).expect("it can be read");
    let command_line = match &config.entries[0].boot {
        EntryBoot::Linux { cmdline, .. } => cmdline.clone(),
        EntryBoot::Efi { .. } => String::new(),
    };
    let entry = layout.last_good_entry(&command_line);
    if config.entries.iter().any(|known| known.name == entry.name) {
        return;
    }
    config.entries.push(entry);
    let text = limine::render(&config);
    for file in [
        Some(main),
        layout.fallback_config.as_deref().map(on_partition),
    ] {
        let Some(file) = file else { continue };
        agent
            .write_file(&file, text.as_bytes(), 0o644)
            .expect("the configuration is written");
    }
}

/// The sums of the files of the last good image.
fn last_good_image(agent: &mut Agent) -> String {
    let kept = layout().last_good().image;
    let files: Vec<String> = kept.files().into_iter().map(on_partition).collect();
    ask(agent, &format!("b2sum {}", files.join(" ")))
}

/// An update leaves a kernel that does not start. The second entry of the
/// menu starts the system as it was, and confirming it heals the first.
#[test]
#[ignore = "installs a system in a VM"]
fn boot_last_good_entry() {
    let (mut scenario, mut agent) = counted_machine();
    add_last_good_entry(&mut agent);
    assert_eq!(settled(&mut agent), "active");
    let image = last_good_image(&mut agent);

    agent = restart(&mut scenario, agent);
    assert_eq!(settled(&mut agent), "active");
    assert_eq!(last_good_image(&mut agent), image, "made again for nothing");
    let good = last_good(&mut agent);

    let usual = layout().image;
    let spoil: Vec<String> = usual
        .files()
        .into_iter()
        .map(|file| format!("head -c 1000000 /dev/urandom > {}", on_partition(file)))
        .collect();
    let config = on_partition(&layout().loader_config);
    ask(
        &mut agent,
        &format!(
            "set -e; mv /usr/lib/modules/$(uname -r) /usr/lib/modules/0-of-the-update; {}; \
             sed -i '1i default_entry: 2' {config}; sync",
            spoil.join("; ")
        ),
    );
    agent = restart(&mut scenario, agent);
    settled(&mut agent);
    assert_eq!(
        flag(&mut agent),
        Some(json!({"snapshot": good, "reason": "chosen"}))
    );
    assert_eq!(root_kind(&mut agent), "overlay");
    ask(&mut agent, "systemctl is-active greetd.service");
    assert_eq!(
        ask(&mut agent, "systemctl --failed --no-legend --plain"),
        ""
    );

    ask(&mut agent, &format!("sed -i 1d {config}"));
    let (code, printed) = shell(
        &mut agent,
        "/usr/bin/rachi snap confirm --json",
        Duration::from_secs(300),
    );
    println!("{printed}");
    assert_eq!(code, Some(0), "the snapshot was not confirmed");
    agent = restart(&mut scenario, agent);
    assert_eq!(
        settled(&mut agent),
        "active",
        "the first entry starts again"
    );
    assert_eq!(flag(&mut agent), None);
    assert_eq!(root_kind(&mut agent), "btrfs");
    power_off(&mut scenario, agent);
}

/// The power goes while the last good image is written: the usual system
/// starts, and its confirmation makes the image whole.
#[test]
#[ignore = "installs a system in a VM"]
fn esp_power_loss() {
    let (mut scenario, mut agent) = counted_machine();
    add_last_good_entry(&mut agent);
    assert_eq!(settled(&mut agent), "active");
    for wait in [300, 1200, 3000] {
        ask(
            &mut agent,
            &format!(
                "set -e; echo other > {}; sync; \
                 systemctl --no-block restart rachi-boot-bless.service",
                on_partition("EFI/rachi/last-good")
            ),
        );
        std::thread::sleep(Duration::from_millis(wait));
        drop(agent);
        scenario.vm.cut_power().expect("the power goes");
        agent = boot(&mut scenario);
        assert_eq!(settled(&mut agent), "active", "cut after {wait} ms");
        assert_eq!(flag(&mut agent), None);
        let left_over = format!(
            "ls {} | grep -c '\\.new$' || true",
            on_partition("EFI/Linux")
        );
        if firmware().is_uefi() {
            assert_eq!(ask(&mut agent, &left_over), "0");
        }
        let record = format!("cat {}", on_partition("EFI/rachi/last-good"));
        assert!(ask(&mut agent, &record).contains("kernel "));
    }
    let config = on_partition(&layout().loader_config);
    ask(
        &mut agent,
        &format!("sed -i '1i default_entry: 2' {config}; sync"),
    );
    agent = restart(&mut scenario, agent);
    settled(&mut agent);
    assert_eq!(root_kind(&mut agent), "overlay", "the image starts");
    power_off(&mut scenario, agent);
}
