//! The trait every compositor implements, and the two refusals that come
//! before anything is asked of it: a missing capability and an unknown
//! contract version.

use rachi_agent::{AgentError, ids};
use rachi_caps::CapSet;

use crate::model::{
    FocusTarget, LayoutMode, LayoutOpts, Output, Window, WindowAction, WindowId, WmEvent,
    Workspace, WorkspaceId,
};
use crate::session::{RestoreReport, WindowSession};
use crate::setup::{
    GeneratedConfig, Issue, KeymapConfig, OutputsConfig, SessionHandle, SessionOpts, WmToml,
};

pub type Result<T> = std::result::Result<T, AgentError>;

/// The capabilities of a compositor.
pub type Caps = CapSet;

/// A blocking stream of what a compositor announces.
pub type EventStream = Box<dyn Iterator<Item = Result<WmEvent>> + Send>;

/// The version of the `wm.*` contract this system speaks. It grows when the
/// shape of the `wm.*` topics changes incompatibly.
pub const CONTRACT_VERSION: u32 = 1;

/// Refuses a module of kind `wm` whose manifest or code speaks another
/// contract version: `module.unsupported`, exit code 6.
pub fn check_contract(module: &str, version: u32) -> Result<()> {
    if version == CONTRACT_VERSION {
        return Ok(());
    }
    Err(AgentError::new(
        ids::MODULE_UNSUPPORTED,
        format!("{module} speaks contract {version}, this system speaks {CONTRACT_VERSION}"),
    )
    .detail("module", module))
}

pub trait Compositor: Send + Sync {
    /// The `<id>` of the module `wm.<id>`: `niri`.
    fn id(&self) -> &'static str;
    fn caps(&self) -> Caps;
    /// The version of the contract of kind `wm` this implementation speaks.
    fn contract(&self) -> u32;

    fn workspaces(&self) -> Result<Vec<Workspace>>;
    fn windows(&self) -> Result<Vec<Window>>;
    fn outputs(&self) -> Result<Vec<Output>>;
    fn events(&self) -> Result<EventStream>;

    fn focus(&self, target: FocusTarget) -> Result<()>;
    fn window_action(&self, window: WindowId, action: WindowAction) -> Result<()>;
    fn apply_layout(
        &self,
        workspace: WorkspaceId,
        mode: LayoutMode,
        opts: &LayoutOpts,
    ) -> Result<()>;

    fn set_outputs(&self, config: &OutputsConfig) -> Result<()>;
    fn set_keymap(&self, config: &KeymapConfig) -> Result<()>;
    fn generate_config(&self, source: &WmToml) -> Result<GeneratedConfig>;
    fn validate_config(&self, config: &GeneratedConfig) -> Result<Vec<Issue>>;
    fn reload(&self) -> Result<()>;

    fn save_session(&self) -> Result<WindowSession>;
    fn restore_session(&self, session: &WindowSession) -> Result<RestoreReport>;

    fn start_session(&self, opts: &SessionOpts) -> Result<SessionHandle>;
    fn stop_session(&self, handle: SessionHandle) -> Result<()>;

    /// The address of the module, `wm.<id>`.
    fn module(&self) -> String {
        format!("wm.{}", self.id())
    }

    /// Refuses with code 6 when the compositor lacks `cap`.
    fn require(&self, cap: rachi_caps::Cap) -> Result<()> {
        self.caps().require(cap, &self.module())
    }

    /// Refuses with code 6 when the compositor speaks an unknown contract.
    fn ensure_contract(&self) -> Result<()> {
        check_contract(&self.module(), self.contract())
    }
}
