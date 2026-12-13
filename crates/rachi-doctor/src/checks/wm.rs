use rachi_module::enabled::Enabled;
use rachi_module::registry::Registry;
use rachi_wm::CONTRACT_VERSION;

use crate::{Check, CheckError, Context, Finding, Fix, Severity};

pub const WM_CONTRACT_MISMATCH: &str = "wm.contract_mismatch";

const KIND_PREFIX: &str = "wm.";

/// The enabled window-manager module against the contract of this system.
/// `rachi-wmd` refuses to serve a module that speaks another contract; this
/// is how the user hears why there is no window manager daemon. What a
/// running module says at runtime (`Compositor::contract`) is told only by
/// the daemon's own refusal (code 6) and its failed unit (`units.failed`).
pub struct WindowManager;

impl Check for WindowManager {
    fn id(&self) -> &'static str {
        "wm.module"
    }

    fn run(&self, context: &mut Context) -> Result<Vec<Finding>, CheckError> {
        let mut host = &mut *context.host;
        let enabled = Enabled::system_only(&mut host, context.paths)?;
        let registry = Registry::read(&mut host, context.paths)?;
        Ok(enabled
            .addresses()
            .iter()
            .filter(|address| address.starts_with(KIND_PREFIX))
            .filter_map(|address| {
                let contract = registry.get(address)?.manifest.contract;
                (contract != CONTRACT_VERSION).then(|| mismatch(address, contract))
            })
            .collect())
    }
}

fn mismatch(address: &str, contract: u32) -> Finding {
    Finding {
        id: WM_CONTRACT_MISMATCH,
        severity: Severity::Warning,
        evidence: format!(
            "{address} speaks contract {contract}, this system speaks {CONTRACT_VERSION}: \
             `rachi-wmd` refuses it and no window manager is served"
        ),
        fix: Some(Fix {
            hint: "Install a version of the module that fits this system, or enable another \
                   wm module"
                .to_owned(),
            command: None,
            auto: false,
        }),
    }
}
