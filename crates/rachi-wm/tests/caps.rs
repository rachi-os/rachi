//! The two refusals before anything is asked: a missing capability and an
//! unknown contract version, both code 6.

use rachi_agent::ExitCode;
use rachi_caps::wm;
use rachi_wm::*;

type Failure = rachi_agent::AgentError;

fn unsupported(error: &Failure) {
    assert_eq!(error.id(), "module.unsupported");
    assert_eq!(error.code(), ExitCode::Unsupported);
    assert_eq!(error.code().as_u8(), 6);
    assert!(error.missing_details().is_empty());
}

#[test]
fn require_missing_cap_is_code_6() {
    let caps: Caps = Caps::of(&[wm::LAYOUT_DWINDLE, wm::WINDOW_ACTIONS]);
    assert_eq!(caps.require(wm::LAYOUT_DWINDLE, "wm.mem"), Ok(()));
    let error = caps.require(wm::LAYOUT_SCROLLING, "wm.mem").unwrap_err();
    unsupported(&error);
    assert_eq!(error.details()["module"], "wm.mem");
    assert_eq!(error.details()["cap"], "layout.scrolling");
}

#[test]
fn unknown_contract_is_code_6() {
    assert_eq!(check_contract("wm.niri", CONTRACT_VERSION), Ok(()));
    for version in [0, CONTRACT_VERSION + 1] {
        let error = check_contract("wm.niri", version).unwrap_err();
        unsupported(&error);
        assert_eq!(error.details()["module"], "wm.niri");
    }
}

struct Stub {
    caps: Caps,
    contract: u32,
}

impl Compositor for Stub {
    fn id(&self) -> &'static str {
        "stub"
    }
    fn caps(&self) -> Caps {
        self.caps.clone()
    }
    fn contract(&self) -> u32 {
        self.contract
    }
    fn workspaces(&self) -> Result<Vec<Workspace>> {
        Ok(vec![])
    }
    fn windows(&self) -> Result<Vec<Window>> {
        Ok(vec![])
    }
    fn outputs(&self) -> Result<Vec<Output>> {
        Ok(vec![])
    }
    fn events(&self) -> Result<EventStream> {
        Ok(Box::new(std::iter::empty()))
    }
    fn focus(&self, _: FocusTarget) -> Result<()> {
        Ok(())
    }
    fn window_action(&self, _: WindowId, _: WindowAction) -> Result<()> {
        Ok(())
    }
    fn apply_layout(&self, _: WorkspaceId, _: LayoutMode, _: &LayoutOpts) -> Result<()> {
        Ok(())
    }
    fn set_outputs(&self, _: &OutputsConfig) -> Result<()> {
        Ok(())
    }
    fn set_keymap(&self, _: &KeymapConfig) -> Result<()> {
        Ok(())
    }
    fn generate_config(&self, _: &WmToml) -> Result<GeneratedConfig> {
        Ok(GeneratedConfig::default())
    }
    fn validate_config(&self, _: &GeneratedConfig) -> Result<Vec<Issue>> {
        Ok(vec![])
    }
    fn reload(&self) -> Result<()> {
        Ok(())
    }
    fn save_session(&self) -> Result<WindowSession> {
        Ok(WindowSession {
            schema_version: 1,
            windows: vec![],
        })
    }
    fn restore_session(&self, _: &WindowSession) -> Result<RestoreReport> {
        Ok(RestoreReport::default())
    }
    fn start_session(&self, _: &SessionOpts) -> Result<SessionHandle> {
        Ok(SessionHandle(1))
    }
    fn stop_session(&self, _: SessionHandle) -> Result<()> {
        Ok(())
    }
}

#[test]
fn the_trait_asks_by_the_address_of_the_module() {
    let stub = Stub {
        caps: Caps::of(&[wm::LAYOUT_TILING]),
        contract: CONTRACT_VERSION + 1,
    };
    assert_eq!(stub.module(), "wm.stub");
    assert_eq!(stub.require(wm::LAYOUT_TILING), Ok(()));
    let missing = stub.require(wm::PIP).unwrap_err();
    unsupported(&missing);
    assert_eq!(missing.details()["module"], "wm.stub");
    unsupported(&stub.ensure_contract().unwrap_err());
    let good = Stub {
        caps: Caps::new(),
        contract: CONTRACT_VERSION,
    };
    assert_eq!(good.ensure_contract(), Ok(()));
}
