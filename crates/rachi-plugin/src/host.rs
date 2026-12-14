//! What a plugin asks of the shell host (05.3, "Хост объявляет слоты").
//!
//! The requirement is derived from `kinds` by [`TABLE`] and joined with `requires.caps`; the
//! manifest has no field for slots. The verdict is held against the capabilities of the enabled
//! implementation of kind `shell`, never against its id.

use rachi_agent::{AgentError, ids};
use rachi_caps::{Cap, CapSet, boot, fs, pkg, shell, wm};

use crate::manifest::Manifest;

/// The slots of the host: hosting of the extension points.
///
/// Pending (T37): the row `shell.slots` is declared in `rachi_caps::shell` in the change that
/// brings the code hosting the slots (01.7). Until then the name lives here and is not part of
/// the registry of `rachi-caps`.
pub const SLOTS: Cap = Cap::new("shell.slots");

/// One row of the table of 05.3: an extension point and what the host must declare for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub point: &'static str,
    pub caps: &'static [Cap],
}

/// The table of 05.3 "extension point -> what the host must declare", in the order of the
/// normative list. It also is the list of the points a manifest may take in `kinds`.
///
/// `bar-widget` lists `shell.qml_host` because the plugins of v1.0 are our own, QML ones; the
/// slot data of a third-party plugin (ADR-0045) comes after v1.0.
pub const TABLE: [Row; 5] = [
    Row {
        point: "bar-widget",
        caps: &[SLOTS, shell::BAR, shell::QML_HOST],
    },
    Row {
        point: "desktop-widget",
        caps: &[SLOTS, shell::QML_HOST],
    },
    Row {
        point: "launcher-provider",
        caps: &[SLOTS, shell::LAUNCHER_UI],
    },
    Row {
        point: "settings-page",
        caps: &[],
    },
    Row {
        point: "service",
        caps: &[],
    },
];

/// The row of an extension point, if the point is one.
pub fn row_of(point: &str) -> Option<&'static Row> {
    TABLE.iter().find(|row| row.point == point)
}

/// A capability by its name: the registry of 01.7 plus the pending [`SLOTS`].
pub fn find_cap(name: &str) -> Option<Cap> {
    let registry = [
        &fs::ALL[..],
        &boot::UEFI_SET,
        &boot::BIOS_SET,
        &pkg::ALL,
        &wm::ALL,
        &shell::ALL,
        &[SLOTS],
    ];
    registry
        .into_iter()
        .flatten()
        .find(|cap| cap.name() == name)
        .copied()
}

/// What the plugin asks of the host: the rows of its `kinds` joined with `requires.caps`, each
/// once. A name that is not a capability is `validate`'s finding and asks nothing here.
pub fn requirement_of(manifest: &Manifest) -> Vec<Cap> {
    let from_kinds = manifest
        .kinds
        .iter()
        .filter_map(|kind| row_of(kind))
        .flat_map(|row| row.caps.iter().copied());
    let declared = manifest
        .requires
        .caps
        .iter()
        .filter_map(|name| find_cap(name));
    let mut caps: Vec<Cap> = Vec::new();
    for cap in from_kinds.chain(declared) {
        if !caps.contains(&cap) {
            caps.push(cap);
        }
    }
    caps
}

/// Whether the plugin loads on the enabled shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Loads,
    /// Not loaded: the host does not declare these. Not broken: another case than a bad check.
    Incompatible {
        missing: Vec<Cap>,
    },
}

/// Holds the requirement of the plugin against the capabilities of the enabled shell
/// (an empty set when none is enabled).
pub fn compatibility(manifest: &Manifest, shell_caps: &CapSet) -> Verdict {
    let missing: Vec<Cap> = requirement_of(manifest)
        .into_iter()
        .filter(|cap| !shell_caps.has(*cap))
        .collect();
    if missing.is_empty() {
        Verdict::Loads
    } else {
        Verdict::Incompatible { missing }
    }
}

/// The gate of `rachi plugin enable`: refuses with code 6 (`module.unsupported`) when the plugin
/// needs what the enabled shell does not declare. `shell` is the address of the enabled
/// implementation of kind `shell` with its capabilities; `None` is the empty state (ADR-0042
/// p. 6), where the refusal names no implementation (`details.module` is null) and a plugin
/// that asks nothing of the host (`service`, `settings-page`) still passes.
pub fn require_shell(
    manifest: &Manifest,
    shell: Option<(&str, &CapSet)>,
) -> Result<(), AgentError> {
    let empty = CapSet::new();
    let (address, caps) = match shell {
        Some((address, caps)) => (Some(address), caps),
        None => (None, &empty),
    };
    let Verdict::Incompatible { missing } = compatibility(manifest, caps) else {
        return Ok(());
    };
    let cap = missing[0];
    let named = address.unwrap_or("no shell");
    Err(AgentError::new(
        ids::MODULE_UNSUPPORTED,
        format!("{named} cannot host {}: it lacks {cap}", manifest.id),
    )
    .detail("module", address)
    .detail("cap", cap.name()))
}
