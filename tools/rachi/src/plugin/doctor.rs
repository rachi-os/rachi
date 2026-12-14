//! The doctor checks of the plugin layer (05.3): receipts, files against receipts, the revision
//! files, and an enabled plugin the enabled shell cannot host.
//!
//! The finding of a right a plugin was denied (ADR-0041) is not here: its journal is written by
//! the gate of T18, which does not exist yet. T18 adds that finding next to these.

use rachi_doctor::{Check, CheckError, Context, Finding, Fix, Severity};
use rachi_plugin::installed::scan;
use rachi_plugin::pending::{self, JOURNAL_PENDING, LEFTOVER};
use rachi_plugin::revision::{self, PlaceState};
use rachi_plugin::validate::FindingId;

use super::enable::enabled_ids;
use super::inventory::{Place, Status, inspect_all, places};
use super::shell::enabled_shell;

pub const INCOMPATIBLE: &str = "plugin.incompatible_with_shell";

/// The ids this layer can raise, in the order of the checks.
pub fn finding_ids() -> Vec<&'static str> {
    vec![
        FindingId::ReceiptUnknown.as_str(),
        FindingId::DirectoryWithoutReceipt.as_str(),
        FindingId::ReceiptHashMismatch.as_str(),
        FindingId::ReceiptModeChanged.as_str(),
        FindingId::ReceiptFileMissing.as_str(),
        FindingId::ReceiptFileExtra.as_str(),
        FindingId::ManifestUnreadable.as_str(),
        revision::PLACE_UNKNOWN,
        JOURNAL_PENDING,
        LEFTOVER,
        INCOMPATIBLE,
    ]
}

pub struct PluginLayer;

fn warning(id: &'static str, evidence: String, hint: &str, command: Option<&str>) -> Finding {
    Finding {
        id,
        severity: Severity::Warning,
        evidence,
        fix: Some(Fix {
            hint: hint.to_owned(),
            command: command.map(str::to_owned),
            auto: false,
        }),
    }
}

fn of_place(place: &Place, findings: &mut Vec<Finding>) {
    for item in scan(&place.plugins_dir, &place.receipts_dir).findings {
        findings.push(warning(
            item.id.as_str(),
            format!("{:?}: {}", place.scope, item.evidence),
            "Reinstall the plugin; a receipt is not repaired in place",
            Some("rachi plugin validate --installed"),
        ));
    }
}

fn of_pending(place: &Place, findings: &mut Vec<Finding>) {
    let found = pending::scan(&place.plugins_dir, &place.receipts_dir);
    for (id, path) in found.journals {
        findings.push(warning(
            JOURNAL_PENDING,
            format!(
                "{:?}: {} is a journal of an interrupted change of {id}",
                place.scope,
                path.display()
            ),
            "The change stopped half way; it is finished or taken back by its journal",
            Some(&format!("rachi plugin recover {id}")),
        ));
    }
    for path in found.leftovers {
        findings.push(warning(
            LEFTOVER,
            format!(
                "{:?}: {} is left from a change",
                place.scope,
                path.display()
            ),
            "Scratch of an interrupted change with no journal; remove it by hand after looking",
            None,
        ));
    }
}

fn of_revision(place: &Place, findings: &mut Vec<Finding>) {
    let file = place.receipts_dir.join("revision.json");
    if let PlaceState::Unknown(reason) = revision::read(&file) {
        findings.push(warning(
            reason.finding_id(),
            format!("{}: {reason:?}", file.display()),
            "The shell loads no plugin from this place; any `rachi plugin` change writes a new file",
            None,
        ));
    }
}

impl Check for PluginLayer {
    fn id(&self) -> &'static str {
        "plugin.layer"
    }

    fn run(&self, context: &mut Context) -> Result<Vec<Finding>, CheckError> {
        let places = places(context.user, context.paths);
        let mut findings = Vec::new();
        for place in &places {
            of_place(place, &mut findings);
            of_pending(place, &mut findings);
            of_revision(place, &mut findings);
        }
        let mut host = &mut *context.host;
        let shell = enabled_shell(&mut host, context.paths, context.user)?;
        let enabled = enabled_ids(context.user)?;
        for found in inspect_all(&places, shell.as_ref(), &enabled) {
            if found.entry.status == Status::Incompatible && found.entry.enabled {
                findings.push(warning(
                    INCOMPATIBLE,
                    format!(
                        "{} is enabled and is not loaded: {} lacks {}",
                        found.entry.id,
                        shell
                            .as_ref()
                            .map_or("no shell", |shell| shell.address.as_str()),
                        found.entry.missing.join(", ")
                    ),
                    "Enable a shell that declares these capabilities, or disable the plugin",
                    Some(&format!("rachi plugin disable {}", found.entry.id)),
                ));
            }
        }
        Ok(findings)
    }
}
