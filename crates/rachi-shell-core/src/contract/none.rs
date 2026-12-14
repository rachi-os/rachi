//! The empty state of the kind `shell` (ADR-0042 p. 6): no implementation is enabled.
//!
//! There is no shell to call, so these cases do not take a [`super::Fixture`]; they take what
//! the harness of the empty state shows: no capability and no implementation id.

use rachi_caps::{CapSet, shell};

use crate::degrade::{Consumer, Degradation, Kept, LOCK_SCENARIOS, degradation};

/// A system where `shell.rachi` was never enabled: `rachi module list` shows no shell.
pub struct NoneFixture {
    caps: CapSet,
}

impl NoneFixture {
    pub fn none() -> Self {
        Self {
            caps: CapSet::new(),
        }
    }

    pub fn caps(&self) -> &CapSet {
        &self.caps
    }

    /// The id of the enabled implementation; there is none, and `--json` prints null.
    pub fn implementation(&self) -> Option<&str> {
        None
    }
}

pub type NoneCase = fn(&NoneFixture);

/// The cases of the empty state, by name, in the order `run_all_none` runs them.
pub const NONE_CASES: &[(&str, NoneCase)] = &[
    (
        "none_hides_what_needs_the_shell",
        none_hides_what_needs_the_shell,
    ),
    ("none_bar_commands_are_code_6", none_bar_commands_are_code_6),
    (
        "none_keeps_tools_and_lock_contract",
        none_keeps_tools_and_lock_contract,
    ),
];

/// # Panics
/// When a case does not hold.
pub fn run_all_none(fixture: &NoneFixture) {
    for (_, case) in NONE_CASES {
        case(fixture);
    }
}

/// The five consumers of the table of 05.1 are degraded as the table says.
fn none_hides_what_needs_the_shell(fixture: &NoneFixture) {
    let expected = [
        (Consumer::KitQml, Degradation::HiddenAndCode6),
        (Consumer::SnapshotBadge, Degradation::HiddenWithFallbacks),
        (Consumer::DevBadge, Degradation::HiddenWithFallbacks),
        (Consumer::BarCommands, Degradation::Code6),
        (Consumer::PresetPlugins, Degradation::AppliedInPart),
    ];
    assert_eq!(expected.map(|(consumer, _)| consumer), Consumer::ALL);
    for (consumer, behaviour) in expected {
        assert_eq!(
            degradation(consumer, fixture.caps()),
            behaviour,
            "{consumer:?}"
        );
    }
    assert!(
        Consumer::SnapshotBadge
            .fallbacks()
            .contains(&"doctor finding")
    );
    assert!(Consumer::DevBadge.fallbacks().contains(&"Ctrl+Alt+F1"));
}

/// `rachi bar *` is code 6 and names no implementation; the CLI's own test runs the binary.
fn none_bar_commands_are_code_6(fixture: &NoneFixture) {
    assert_eq!(
        degradation(Consumer::BarCommands, fixture.caps()),
        Degradation::Code6
    );
    assert_eq!(fixture.implementation(), None);
    assert!(Consumer::BarCommands.needs().contains(&shell::BAR));
}

/// What the empty state does not weaken: the tooling, snapshots, the installer, the apps, the
/// plugin settings pages and the lock, whose scenarios are the contract of the kind.
fn none_keeps_tools_and_lock_contract(fixture: &NoneFixture) {
    for kept in Kept::ALL {
        let demanded = kept.demanded_of_an_implementation();
        match kept {
            Kept::Lock => assert_eq!(demanded, [shell::LOCK]),
            other => assert!(demanded.is_empty(), "{other:?}"),
        }
    }
    assert!(!fixture.caps().has(shell::LOCK));
    assert!(shell::ALL.contains(&shell::LOCK));
    assert_eq!(
        LOCK_SCENARIOS,
        [
            "session_lock_password_isolation",
            "lock_client_crash",
            "lock_shell_crash",
            "session_lock_idle",
            "session_lock_before_sleep",
        ]
    );
}
