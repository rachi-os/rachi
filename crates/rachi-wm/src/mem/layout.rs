//! `apply_layout` on the in-memory compositor.
//!
//! Supported fields: `gaps`, `borders`, `ratio` and `master_count` (kept as
//! given, `ratio` strictly between 0 and 1) and `variant`, whose `dwindle` is
//! taken only because the capability `layout.dwindle` is declared. `columns`
//! belongs to the scrolling mode this compositor lacks, so it is refused with
//! code 6 in every mode, never ignored.

use rachi_caps::{Cap, wm};

use super::state::{State, unknown, unsupported};
use crate::compositor::Result;
use crate::model::{LayoutMode, LayoutOpts, TilingVariant, WmEvent, WorkspaceId};

fn mode_cap(mode: LayoutMode) -> Cap {
    match mode {
        LayoutMode::Scrolling => wm::LAYOUT_SCROLLING,
        LayoutMode::Tiling => wm::LAYOUT_TILING,
        LayoutMode::Floating => wm::LAYOUT_FLOATING,
    }
}

impl State {
    pub(super) fn apply_layout(
        &mut self,
        workspace: WorkspaceId,
        mode: LayoutMode,
        opts: &LayoutOpts,
    ) -> Result<Vec<WmEvent>> {
        self.require(mode_cap(mode))?;
        self.check_opts(mode, opts)?;
        let index = self
            .workspaces
            .iter()
            .position(|state| state.id == workspace)
            .ok_or_else(|| unknown("workspace", workspace.0))?;
        self.workspaces[index].mode = mode;
        self.workspaces[index].opts = opts.clone();
        Ok(vec![WmEvent::LayoutChanged { workspace, mode }])
    }

    fn check_opts(&self, mode: LayoutMode, opts: &LayoutOpts) -> Result<()> {
        if opts.columns.is_some() {
            return Err(unsupported("layout.columns"));
        }
        if let Some(ratio) = opts.ratio
            && !(ratio > 0.0 && ratio < 1.0)
        {
            return Err(rachi_agent::AgentError::invalid_input(format!(
                "ratio {ratio} is not between 0 and 1"
            )));
        }
        if let Some(variant) = opts.variant {
            if mode != LayoutMode::Tiling {
                return Err(rachi_agent::AgentError::invalid_input(
                    "a variant belongs to the tiling mode",
                ));
            }
            if variant == TilingVariant::Dwindle {
                self.require(wm::LAYOUT_DWINDLE)?;
            }
        }
        Ok(())
    }
}
