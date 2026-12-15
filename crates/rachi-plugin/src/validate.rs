//! The static rules of `rachi plugin validate` (05.3). Pure: the manifest in, findings out.

use rachi_module::manifest::Kind;
use schemars::JsonSchema;
use serde::Serialize;

use crate::host::{find_cap, row_of};
use crate::manifest::Manifest;
use crate::permissions;

/// Something wrong with a manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Finding {
    pub id: FindingId,
    /// The value that is wrong, with what to do about it where that helps.
    pub evidence: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub enum FindingId {
    /// A `kinds` entry that is not an extension point of 05.3.
    #[serde(rename = "plugin.manifest_unknown_kind")]
    UnknownKind,
    /// A name in `requires.caps` that is not in the registry (01.7).
    #[serde(rename = "plugin.manifest_unknown_cap")]
    UnknownCap,
    /// A key of `entryPoints` whose kind is not in `kinds`.
    #[serde(rename = "plugin.manifest_entrypoint_without_kind")]
    EntryPointWithoutKind,
    /// A bar widget without `barWidget.priority` (16.1).
    #[serde(rename = "plugin.manifest_barwidget_without_priority")]
    BarWidgetWithoutPriority,
    /// A `kinds` entry names a layer of the system: that is a module, not a plugin.
    #[serde(rename = "plugin.manifest_layer_replacement")]
    LayerReplacement,
    /// A right that expands to no row of the allowlist (ADR-0041).
    #[serde(rename = "plugin.manifest_ungenerable_permission")]
    UngenerablePermission,
    /// The receipt of a plugin is unreadable, incomplete or written by a newer RachiOS: the
    /// directory is unknown and is not loaded.
    #[serde(rename = "plugin.receipt_unknown")]
    ReceiptUnknown,
    /// A plugin directory that no receipt vouches for.
    #[serde(rename = "plugin.directory_without_receipt")]
    DirectoryWithoutReceipt,
    /// A file whose bytes differ from the receipt.
    #[serde(rename = "plugin.receipt_hash_mismatch")]
    ReceiptHashMismatch,
    /// A file whose permission bits differ from the receipt.
    #[serde(rename = "plugin.receipt_mode_changed")]
    ReceiptModeChanged,
    /// A file of the receipt that is not on disk.
    #[serde(rename = "plugin.receipt_file_missing")]
    ReceiptFileMissing,
    /// A file on disk that the receipt does not list.
    #[serde(rename = "plugin.receipt_file_extra")]
    ReceiptFileExtra,
    /// The manifest of an installed plugin cannot be read.
    #[serde(rename = "plugin.installed_manifest_unreadable")]
    ManifestUnreadable,
    /// `Process`, `XMLHttpRequest`, a `file:`/`http:`/`https:` load or `Quickshell.Io` in the QML or
    /// JavaScript of the plugin (ADR-0018 p. 7, 05.4).
    #[serde(rename = "plugin.qml_runtime_boundary")]
    QmlRuntimeBoundary,
    /// A loop in the QML or JavaScript of the plugin: `for`, `while`, `forEach`, `map`, ...
    #[serde(rename = "plugin.qml_js_loop")]
    QmlJsLoop,
    /// A JS function of more than 15 lines in the plugin.
    #[serde(rename = "plugin.qml_js_function_length")]
    QmlJsFunctionLength,
    /// A file or directory of the plugin that `validate` did not read: a symlink (never followed), not a
    /// regular file, too large, not UTF-8, unreadable, too deep, or past the entry limit.
    #[serde(rename = "plugin.file_not_checked")]
    FileNotChecked,
}

impl FindingId {
    /// The id as it is printed: `plugin.manifest_unknown_kind`. The same text as the `serde` name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnknownKind => "plugin.manifest_unknown_kind",
            Self::UnknownCap => "plugin.manifest_unknown_cap",
            Self::EntryPointWithoutKind => "plugin.manifest_entrypoint_without_kind",
            Self::BarWidgetWithoutPriority => "plugin.manifest_barwidget_without_priority",
            Self::LayerReplacement => "plugin.manifest_layer_replacement",
            Self::UngenerablePermission => "plugin.manifest_ungenerable_permission",
            Self::ReceiptUnknown => "plugin.receipt_unknown",
            Self::DirectoryWithoutReceipt => "plugin.directory_without_receipt",
            Self::ReceiptHashMismatch => "plugin.receipt_hash_mismatch",
            Self::ReceiptModeChanged => "plugin.receipt_mode_changed",
            Self::ReceiptFileMissing => "plugin.receipt_file_missing",
            Self::ReceiptFileExtra => "plugin.receipt_file_extra",
            Self::ManifestUnreadable => "plugin.installed_manifest_unreadable",
            Self::QmlRuntimeBoundary => "plugin.qml_runtime_boundary",
            Self::QmlJsLoop => "plugin.qml_js_loop",
            Self::QmlJsFunctionLength => "plugin.qml_js_function_length",
            Self::FileNotChecked => "plugin.file_not_checked",
        }
    }

    pub fn name(self) -> String {
        self.as_str().to_owned()
    }
}

pub(crate) fn finding(id: FindingId, evidence: impl Into<String>) -> Finding {
    Finding {
        id,
        evidence: evidence.into(),
    }
}

/// Everything wrong with the manifest, in the order of its fields; empty when it may be installed.
pub fn validate(manifest: &Manifest) -> Vec<Finding> {
    let mut findings = Vec::new();
    check_kinds(manifest, &mut findings);
    check_entry_points(manifest, &mut findings);
    check_bar_widget(manifest, &mut findings);
    check_permissions(manifest, &mut findings);
    for name in &manifest.requires.caps {
        if find_cap(name).is_none() {
            findings.push(finding(FindingId::UnknownCap, name));
        }
    }
    findings
}

fn check_kinds(manifest: &Manifest, findings: &mut Vec<Finding>) {
    for kind in &manifest.kinds {
        if row_of(kind).is_some() {
            continue;
        }
        if Kind::of(kind).is_some() {
            findings.push(finding(
                FindingId::LayerReplacement,
                format!("{kind}: a layer is replaced by a module (rachi-mod-{kind}-<id>), not by a plugin"),
            ));
        } else {
            findings.push(finding(FindingId::UnknownKind, kind));
        }
    }
}

fn check_entry_points(manifest: &Manifest, findings: &mut Vec<Finding>) {
    let points = &manifest.entry_points;
    let keys = [
        ("barWidget", "bar-widget", &points.bar_widget),
        ("desktopWidget", "desktop-widget", &points.desktop_widget),
        (
            "launcherProvider",
            "launcher-provider",
            &points.launcher_provider,
        ),
        ("settingsPage", "settings-page", &points.settings_page),
    ];
    for (key, kind, file) in keys {
        if file.is_some() && !manifest.kinds.iter().any(|taken| taken == kind) {
            findings.push(finding(FindingId::EntryPointWithoutKind, key));
        }
    }
}

fn check_bar_widget(manifest: &Manifest, findings: &mut Vec<Finding>) {
    let is_bar_widget = manifest.kinds.iter().any(|kind| kind == "bar-widget");
    let has_priority = manifest
        .bar_widget
        .as_ref()
        .is_some_and(|widget| widget.priority.is_some());
    if is_bar_widget && !has_priority {
        findings.push(finding(
            FindingId::BarWidgetWithoutPriority,
            "barWidget.priority",
        ));
    }
}

fn check_permissions(manifest: &Manifest, findings: &mut Vec<Finding>) {
    for (right, items) in &manifest.permissions {
        let known = permissions::ALLOWLIST.iter().any(|row| row.right == right);
        if !known {
            findings.push(finding(FindingId::UngenerablePermission, right));
            continue;
        }
        for item in items
            .iter()
            .filter(|item| !permissions::expands(right, item))
        {
            findings.push(finding(
                FindingId::UngenerablePermission,
                format!("{right}: {item}"),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_printed_name_is_the_serde_name() {
        let all = [
            FindingId::UnknownKind,
            FindingId::UnknownCap,
            FindingId::EntryPointWithoutKind,
            FindingId::BarWidgetWithoutPriority,
            FindingId::LayerReplacement,
            FindingId::UngenerablePermission,
            FindingId::ReceiptUnknown,
            FindingId::DirectoryWithoutReceipt,
            FindingId::ReceiptHashMismatch,
            FindingId::ReceiptModeChanged,
            FindingId::ReceiptFileMissing,
            FindingId::ReceiptFileExtra,
            FindingId::ManifestUnreadable,
        ];
        for id in all {
            let serde_name = serde_json::to_value(id).unwrap();
            assert_eq!(serde_name, id.as_str());
        }
    }
}
