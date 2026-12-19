//! The changes a run journaled, read back for undo.
//!
//! Every `progress` line of the apply and of the protection carries one key
//! that says what is about to be changed. This is the one place that knows
//! those keys; the reversals in `reverse.rs` know nothing of the JSON.

use serde::Deserialize;
use serde_json::Value;

use crate::aside::MovedAside;
use crate::journal::{JournalEntry, StepState};

/// The step that undo itself is journaled as. Its own lines never count as
/// changes to take back.
pub(crate) const UNDO_STEP: &str = "undo";

/// A defaults link as `lay_defaults` journals it before making it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct LinkMade {
    pub link: String,
    pub target: String,
    /// Directories the run made for the link, outermost first. Records of
    /// older versions do not have them.
    #[serde(default)]
    pub made_directories: Vec<String>,
}

#[derive(Deserialize)]
struct LaidFile {
    path: String,
}

#[derive(Deserialize)]
struct WrittenFile {
    path: String,
    existed: bool,
    #[serde(default)]
    made_directories: Vec<String>,
}

/// One change of a run, by what it needs to be taken back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    MovedAside(MovedAside),
    AddedPackages(Vec<String>),
    LaidFile {
        path: String,
    },
    DefaultsLink(LinkMade),
    EnabledService(String),
    EnabledModule(String),
    EnabledUserUnit(String),
    WrittenFile {
        path: String,
        existed: bool,
        made_directories: Vec<String>,
    },
    /// The boot entry of ours, created in the firmware.
    BootEntry,
    /// The boot order was changed; the record has the one it was.
    BootOrder,
}

/// A change with the line it came from, so that undo can journal the same
/// words before it reverses it.
#[derive(Clone, Debug)]
pub(crate) struct Journaled {
    pub detail: Value,
    pub change: Change,
}

impl Change {
    /// The change a `progress` detail names; `None` for a line this version
    /// does not know, which then is left alone.
    pub fn parse(detail: &Value) -> Option<Self> {
        let object = detail.as_object()?;
        let field = |name: &str| object.get(name).cloned();
        if let Some(value) = field("moved_aside") {
            return serde_json::from_value(value).ok().map(Self::MovedAside);
        }
        if let Some(value) = field("added_packages") {
            return serde_json::from_value(value).ok().map(Self::AddedPackages);
        }
        if let Some(value) = field("laid_file") {
            let laid: LaidFile = serde_json::from_value(value).ok()?;
            return Some(Self::LaidFile { path: laid.path });
        }
        if let Some(value) = field("defaults_link") {
            return serde_json::from_value(value).ok().map(Self::DefaultsLink);
        }
        if let Some(value) = field("enabled_service") {
            return serde_json::from_value(value).ok().map(Self::EnabledService);
        }
        if let Some(value) = field("enabled_module") {
            return serde_json::from_value(value).ok().map(Self::EnabledModule);
        }
        if let Some(value) = field("enabled_user_unit") {
            return serde_json::from_value(value)
                .ok()
                .map(Self::EnabledUserUnit);
        }
        if field("boot_entry").is_some() {
            return Some(Self::BootEntry);
        }
        if field("boot_order_changed").is_some() {
            return Some(Self::BootOrder);
        }
        let written: WrittenFile = serde_json::from_value(field("written_file")?).ok()?;
        Some(Self::WrittenFile {
            path: written.path,
            existed: written.existed,
            made_directories: written.made_directories,
        })
    }
}

/// The changes the run made or started to make, newest first: undo walks
/// them in this order, so a change is taken back before the one it stood on.
/// A line of undo itself is not a change.
pub(crate) fn newest_first(entries: &[JournalEntry]) -> Vec<Journaled> {
    entries
        .iter()
        .rev()
        .filter(|entry| entry.state == StepState::Progress && entry.step != UNDO_STEP)
        .filter_map(|entry| {
            let detail = entry.detail.clone()?;
            let change = Change::parse(&detail)?;
            Some(Journaled { detail, change })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn every_key_the_apply_writes_is_known() {
        let lines = [
            json!({ "added_packages": ["rachi"] }),
            json!({ "enabled_service": "a.service" }),
            json!({ "enabled_module": "shell.rachi" }),
            json!({ "enabled_user_unit": "a.service" }),
            json!({ "laid_file": { "path": "/x", "existed": false } }),
            json!({ "written_file": { "path": "/y", "existed": true } }),
            json!({ "defaults_link": {
                "user": "a", "link": "/l", "target": "/t", "uid": 1, "gid": 2 } }),
            json!({ "boot_entry": { "label": "RachiOS" } }),
            json!({ "boot_order_changed": { "before": ["0000"] } }),
            json!({ "moved_aside": {
                "user": "a", "from": "/f", "to": "/t", "uid": 1, "gid": 2 } }),
        ];
        for line in &lines {
            assert!(Change::parse(line).is_some(), "{line}");
        }
        assert_eq!(Change::parse(&json!({ "something": 1 })), None);
    }
}
