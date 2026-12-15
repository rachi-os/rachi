//! The doctor checks of the plugin layer (05.3): receipts, files against receipts, the revision
//! files, and an enabled plugin the enabled shell cannot host.
//!
//! The finding of a right a plugin was denied (ADR-0041) reads the journals the gates write
//! (`rachi_plugin::denials`): the one of the user's own daemons in the user's state, and the one
//! system daemons keep for this uid under the system's state (ADR-0066). One finding per plugin
//! and right, with the count.

use rachi_doctor::{Check, CheckError, Context, Finding, Fix, Severity};
use rachi_plugin::denials::{self, PERMISSION_DENIED};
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
        PERMISSION_DENIED,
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

/// One finding for each (plugin, right) in the journals, in the order they first appear.
fn of_denials(journaled: Vec<denials::Denial>, findings: &mut Vec<Finding>) {
    let mut counted: Vec<(String, String, usize)> = Vec::new();
    for denial in journaled {
        match counted
            .iter_mut()
            .find(|(plugin, right, _)| *plugin == denial.plugin && *right == denial.right)
        {
            Some((_, _, count)) => *count += 1,
            None => counted.push((denial.plugin, denial.right, 1)),
        }
    }
    for (plugin, right, count) in counted {
        findings.push(warning(
            PERMISSION_DENIED,
            format!("{plugin} was denied {right} ({count} times in the journal)"),
            "Declare the right in the manifest of the plugin and reinstall it, or leave it denied",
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
        let mut journaled = context
            .user
            .map(|user| denials::read(&user.plugin_denials_file()))
            .unwrap_or_default();
        let own = context.host.effective_uid();
        journaled.extend(denials::read_system(
            &context.paths.plugin_denials_dir(),
            own,
        ));
        of_denials(journaled, &mut findings);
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
