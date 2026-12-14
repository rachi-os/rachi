//! What loses its element when the shell lacks a capability: the table of 05.1,
//! "Деградация без реализации вида".
//!
//! The same rule holds for a shell without the capability and for the empty state, where no
//! implementation of the kind is enabled (ADR-0042 p. 6): no capability, the element is
//! hidden and the command answers code 6 (01.7, ADR-0019 p. 3).

use rachi_caps::{Cap, CapSet, shell};

/// The consumers of the table of 05.1, one row each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consumer {
    /// The QML part of the first wave of Kit.
    KitQml,
    /// The badge "Snapshot #N".
    SnapshotBadge,
    /// The badge "DEV" and the button that leaves the dev mode.
    DevBadge,
    /// `rachi bar *`.
    BarCommands,
    /// Theme presets with `requires.plugins`.
    PresetPlugins,
}

impl Consumer {
    pub const ALL: [Consumer; 5] = [
        Consumer::KitQml,
        Consumer::SnapshotBadge,
        Consumer::DevBadge,
        Consumer::BarCommands,
        Consumer::PresetPlugins,
    ];

    /// The capabilities the consumer works with, each one enough for its element
    /// (`KitQml` loses its part when any of them is missing).
    pub const fn needs(self) -> &'static [Cap] {
        match self {
            Consumer::KitQml => &[shell::QML_HOST, shell::CONTROL_CENTER, shell::LAUNCHER_UI],
            Consumer::SnapshotBadge | Consumer::DevBadge | Consumer::BarCommands => &[shell::BAR],
            Consumer::PresetPlugins => &[shell::QML_HOST],
        }
    }
}

/// How the consumer behaves without its capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Degradation {
    /// Nothing is lost.
    Works,
    /// The element is hidden, the commands answer code 6; the Rust service and the CLI work.
    HiddenAndCode6,
    /// The element is not there; the parallel channels in [`Consumer::fallbacks`] remain.
    HiddenWithFallbacks,
    /// The command answers code 6.
    Code6,
    /// The preset applies in part, as without `caps`.
    AppliedInPart,
}

impl Consumer {
    /// The channels that remain when the element is hidden (05.1, 15.3, 21.1); empty when
    /// the table names none.
    pub const fn fallbacks(self) -> &'static [&'static str] {
        match self {
            Consumer::SnapshotBadge => &[
                "login notification",
                "starship segment",
                "doctor finding",
                "banner in hub and packages",
            ],
            Consumer::DevBadge => &["Ctrl+Alt+F1", "unlock"],
            Consumer::KitQml | Consumer::BarCommands | Consumer::PresetPlugins => &[],
        }
    }

    const fn when_missing(self) -> Degradation {
        match self {
            Consumer::KitQml => Degradation::HiddenAndCode6,
            Consumer::SnapshotBadge | Consumer::DevBadge => Degradation::HiddenWithFallbacks,
            Consumer::BarCommands => Degradation::Code6,
            Consumer::PresetPlugins => Degradation::AppliedInPart,
        }
    }
}

/// The behaviour of `consumer` on a shell that declares `caps` (none: the empty set).
pub fn degradation(consumer: Consumer, caps: &CapSet) -> Degradation {
    if consumer.needs().iter().all(|cap| caps.has(*cap)) {
        Degradation::Works
    } else {
        consumer.when_missing()
    }
}

/// What keeps working under every implementation of the kind and in the empty state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// The `rachi` tooling and its transactions.
    Tools,
    Snapshots,
    /// Boot into a snapshot.
    SnapshotBoot,
    Installer,
    /// The cxx-qt apps: Hub, Packages, Snapshots.
    CxxQtApps,
    /// `settings-page` plugins: Hub loads them, not the shell.
    SettingsPagePlugins,
    /// The lock screen, mandatory for every implementation (`shell.lock`, ADR-0042 p. 4).
    Lock,
}

impl Kept {
    pub const ALL: [Kept; 7] = [
        Kept::Tools,
        Kept::Snapshots,
        Kept::SnapshotBoot,
        Kept::Installer,
        Kept::CxxQtApps,
        Kept::SettingsPagePlugins,
        Kept::Lock,
    ];

    /// What the shell must declare for this to work: nothing, except that the lock is
    /// demanded of every implementation when it is enabled (ADR-0042 p. 4), so it is never a
    /// reason to hide anything in the empty state.
    pub const fn demanded_of_an_implementation(self) -> &'static [Cap] {
        match self {
            Kept::Lock => &[shell::LOCK],
            _ => &[],
        }
    }
}

/// The scenarios of the lock every implementation passes (05.1); the empty state has no
/// shell to run them on and does not weaken them.
pub const LOCK_SCENARIOS: [&str; 5] = [
    "session_lock_password_isolation",
    "lock_client_crash",
    "lock_shell_crash",
    "session_lock_idle",
    "session_lock_before_sleep",
];
