//! The tiling mode in the state (04.3): windows opened, moved or closed on a
//! workspace in `tiling` go through its [`MasterStack`]; every action of the
//! stack is a decision with the words that explain it.

use super::floating::{Action, State};
use super::journal::Decision;
use super::tiling::{MasterStack, TilingAction};
use crate::model::{LayoutMode, Window, WindowId, WorkspaceId};

impl State {
    /// A window enters a tiling workspace: un-floated, then placed by the
    /// stack (the master first, the others in the stack column).
    pub(super) fn tile_new(&mut self, window: &Window) -> Vec<Decision> {
        let Some(workspace) = window.workspace else {
            return Vec::new();
        };
        let because = format!(
            "window {} on workspace {} in tiling",
            window.id.0, workspace.0
        );
        let mut decisions = Vec::new();
        if window.state.floating {
            self.set_tracked_floating(window.id, false);
            decisions.push(Decision {
                action: Action::SetFloating {
                    window: window.id,
                    floating: false,
                },
                reason: format!("{because}: tiling holds no floating window"),
            });
        }
        let ratio = self.master_ratio(workspace);
        let stack = self
            .stacks
            .entry(workspace)
            .or_insert_with(|| MasterStack::new(ratio));
        decisions.extend(explained(&because, stack.open(window.id)));
        decisions
    }

    /// A window left a tiling workspace (closed or moved away): the stack
    /// closes the gap.
    pub(super) fn untile(&mut self, workspace: WorkspaceId, window: WindowId) -> Vec<Decision> {
        let because = format!(
            "window {} left workspace {} in tiling",
            window.0, workspace.0
        );
        match self.stacks.get_mut(&workspace) {
            Some(stack) => explained(&because, stack.close(window)),
            None => Vec::new(),
        }
    }

    pub(super) fn closed(&mut self, id: WindowId) -> Vec<Decision> {
        match self.windows.remove(&id).and_then(|window| window.workspace) {
            Some(workspace) => self.untile(workspace, id),
            None => Vec::new(),
        }
    }

    /// A known window changed; only a change of workspace asks the layout.
    pub(super) fn moved(&mut self, window: Window) -> Vec<Decision> {
        let previous = self.windows.insert(window.id, window.clone());
        let Some(previous) = previous.filter(|old| old.workspace != window.workspace) else {
            return Vec::new();
        };
        let mut decisions = previous
            .workspace
            .map_or_else(Vec::new, |old| self.untile(old, window.id));
        match self.mode_of(window.workspace) {
            LayoutMode::Floating => decisions.extend(self.float_new(&window, "moved here")),
            LayoutMode::Tiling => decisions.extend(self.tile_new(&window)),
            LayoutMode::Scrolling => {}
        }
        decisions
    }
}

fn explained(because: &str, actions: Vec<TilingAction>) -> Vec<Decision> {
    actions
        .into_iter()
        .map(|action| Decision {
            reason: format!("{because}: {}", describe(&action)),
            action: Action::Tile(action),
        })
        .collect()
}

fn describe(action: &TilingAction) -> String {
    match *action {
        TilingAction::ConsumeOrExpelLeft { window } => {
            format!("window {} joins the column on its left", window.0)
        }
        TilingAction::SetColumnWidth { window, proportion } => format!(
            "the column of window {} takes {:.0}% of the width",
            window.0,
            proportion * 100.0
        ),
        TilingAction::SetWindowHeight { window, proportion } => format!(
            "window {} takes {:.0}% of the height of its column",
            window.0,
            proportion * 100.0
        ),
    }
}
