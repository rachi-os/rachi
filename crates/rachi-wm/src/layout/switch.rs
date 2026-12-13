//! A workspace changes its mode with windows on it (04.2): every window is
//! brought to what the new mode holds, none is closed or sent away.
//!
//! | to | what happens |
//! |---|---|
//! | `floating` | every tiled window floats, at its remembered place or on the cascade |
//! | `tiling` | every floating window is un-floated, windows sharing a column are expelled into columns of their own, then the stack tiles them all |
//! | `scrolling` | every floating window is un-floated; widths stay as they are |
//!
//! The model has no columns of its own to read: it infers them from the
//! places of the tiled windows (windows with one left edge share a column)
//! and orders the strip by those places; windows without a place, and the
//! ones just un-floated, come after, by id. A stale place is a wrong guess,
//! which the next switch corrects.

use super::floating::{Action, State};
use super::journal::Decision;
use super::tiling::{MasterStack, TilingAction};
use crate::columns::Columns;
use crate::model::{LayoutMode, Window, WindowId, WorkspaceId};

impl State {
    pub(super) fn switch(&mut self, workspace: WorkspaceId, mode: LayoutMode) -> Vec<Decision> {
        let before = self.mode_of(Some(workspace));
        self.modes.insert(workspace, mode);
        if before == mode {
            return Vec::new();
        }
        self.stacks.remove(&workspace);
        let members: Vec<Window> = self
            .windows
            .values()
            .filter(|window| window.workspace == Some(workspace))
            .cloned()
            .collect();
        let because = format!("workspace {} switched {before:?} -> {mode:?}", workspace.0);
        let mut decisions = Vec::new();
        if mode == LayoutMode::Tiling {
            return self.retile(workspace, members);
        }
        for window in members {
            match mode {
                LayoutMode::Floating if !window.state.floating => {
                    decisions.extend(self.float_new(&window, "switched"));
                }
                LayoutMode::Scrolling => decisions.extend(self.unfloat(&window, &because)),
                _ => {}
            }
        }
        decisions
    }

    /// Un-floats what floats, expels what shares a column, and lets the stack
    /// place every window in the order of the strip.
    fn retile(&mut self, workspace: WorkspaceId, members: Vec<Window>) -> Vec<Decision> {
        let because = format!("workspace {} switched to Tiling", workspace.0);
        let mut decisions = Vec::new();
        let (tiled, floating): (Vec<Window>, Vec<Window>) = members
            .into_iter()
            .partition(|window| !window.state.floating);
        let mut strip = Columns::from_groups(column_groups(&tiled));
        for window in strip.windows() {
            while strip.column_of(window).len() > 1 {
                strip.consume_or_expel_left(window);
                decisions.push(Decision {
                    action: Action::Tile(TilingAction::ConsumeOrExpelLeft { window }),
                    reason: format!(
                        "{because}: window {} shared a column and gets one of its own",
                        window.0
                    ),
                });
            }
        }
        let mut order = strip.windows();
        order.extend(floating.iter().map(|window| window.id));
        let ratio = self.master_ratio(workspace);
        self.stacks.insert(workspace, MasterStack::new(ratio));
        for id in order {
            if let Some(window) = self.windows.get(&id).cloned() {
                decisions.extend(self.tile_new(&window));
            }
        }
        decisions
    }

    fn unfloat(&mut self, window: &Window, because: &str) -> Vec<Decision> {
        if !window.state.floating {
            return Vec::new();
        }
        self.set_tracked_floating(window.id, false);
        vec![Decision {
            action: Action::SetFloating {
                window: window.id,
                floating: false,
            },
            reason: format!(
                "window {}: {because}: scrolling holds no floating window",
                window.id.0
            ),
        }]
    }
}

/// The columns of tiled windows read from their places: one left edge, one
/// column, top to bottom; a window without a place is a column of its own at
/// the end.
fn column_groups(tiled: &[Window]) -> Vec<Vec<WindowId>> {
    let mut placed: Vec<(i32, i32, WindowId)> = Vec::new();
    let mut unplaced = Vec::new();
    for window in tiled {
        match window.geometry {
            Some(rect) => placed.push((rect.x, rect.y, window.id)),
            None => unplaced.push(vec![window.id]),
        }
    }
    placed.sort_unstable();
    let mut groups: Vec<(i32, Vec<WindowId>)> = Vec::new();
    for (x, _, id) in placed {
        match groups.last_mut() {
            Some((edge, windows)) if *edge == x => windows.push(id),
            _ => groups.push((x, vec![id])),
        }
    }
    let mut columns: Vec<Vec<WindowId>> = groups.into_iter().map(|(_, windows)| windows).collect();
    columns.extend(unplaced);
    columns
}
