//! Which `wm.*` module the system has enabled, and whether its manifest
//! speaks the contract of this system.
//!
//! The same facts `rachi doctor` reads for its finding
//! `wm.contract_mismatch`; the daemon refuses here, doctor tells why.

use rachi_agent::{AgentError, ids};
use rachi_host::Host;
use rachi_module::enabled::Enabled;
use rachi_module::registry::Registry;
use rachi_paths::SystemPaths;
use rachi_wm::check_contract;

const KIND_PREFIX: &str = "wm.";

fn refused(reason: impl Into<String>) -> AgentError {
    AgentError::new(ids::MODULE_UNSUPPORTED, reason)
}

/// The address (`wm.niri`) of the one enabled window-manager module. None, or
/// more than one, or one that is not installed or speaks another contract,
/// is code 6.
pub fn enabled_wm(host: &mut impl Host, paths: &SystemPaths) -> Result<String, AgentError> {
    let enabled = Enabled::system_only(host, paths)?;
    let registry = Registry::read(host, paths)?;
    let mut wms = enabled
        .addresses()
        .into_iter()
        .filter(|address| address.starts_with(KIND_PREFIX));
    let address = wms
        .next()
        .ok_or_else(|| refused("no window manager module is enabled (wm.*)"))?;
    if let Some(other) = wms.next() {
        return Err(refused(format!(
            "{address} and {other} are both enabled: one wm module may be"
        ))
        .detail("module", address));
    }
    let installed = registry.get(&address).ok_or_else(|| {
        refused(format!("{address} is enabled and not installed"))
            .detail("module", address.as_str())
    })?;
    check_contract(&address, installed.manifest.contract)?;
    Ok(address)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rachi_host::FakeHost;

    use super::*;

    fn system() -> SystemPaths {
        SystemPaths::new(PathBuf::from("/fake-root"))
    }

    fn host(enabled: &[&str], installed: &[(&str, u32)]) -> FakeHost {
        let list = enabled
            .iter()
            .map(|address| format!("\"{address}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let mut host = FakeHost::new().with_file(
            system().modules_config(),
            format!("schema = 1\nenabled = [{list}]\n"),
        );
        for (id, contract) in installed {
            host = host.with_file(
                system().modules_dir().join(format!("wm/{id}.toml")),
                format!("id = \"{id}\"\nkind = \"wm\"\ncontract = {contract}\ncaps = []\n"),
            );
        }
        host
    }

    fn code_of(result: Result<String, AgentError>) -> String {
        result.expect_err("refused").id().to_owned()
    }

    #[test]
    fn the_enabled_module_of_this_contract_is_chosen() {
        let mut host = host(&["wm.niri"], &[("niri", rachi_wm::CONTRACT_VERSION)]);
        assert_eq!(enabled_wm(&mut host, &system()).unwrap(), "wm.niri");
    }

    #[test]
    fn another_contract_none_two_or_a_missing_module_is_module_unsupported() {
        let mut other = host(&["wm.niri"], &[("niri", rachi_wm::CONTRACT_VERSION + 1)]);
        let mut none = host(&[], &[("niri", rachi_wm::CONTRACT_VERSION)]);
        let mut two = host(&["wm.niri", "wm.hyprland"], &[("niri", 1), ("hyprland", 1)]);
        let mut missing = host(&["wm.niri"], &[]);
        for host in [&mut other, &mut none, &mut two, &mut missing] {
            assert_eq!(
                code_of(enabled_wm(host, &system())),
                ids::MODULE_UNSUPPORTED.id
            );
        }
    }
}
