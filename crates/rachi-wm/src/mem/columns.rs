//! The tiled windows of the in-memory compositor as columns (the model of
//! `crate::columns`), and the three actions that move them. A window gets
//! its place from its column; a floating window keeps the place it was
//! given.

use std::collections::BTreeMap;

use rachi_agent::AgentError;

use super::state::State;
use crate::columns::check_proportion;
use crate::compositor::Result;
use crate::model::{Window, WindowAction, WindowId, WmEvent, WorkspaceId};

impl State {
    /// The size of the area the columns fill: the first output, logical.
    fn area(&self) -> (u32, u32) {
        self.outputs.first().map_or((1920, 1080), |output| {
            let scale = if output.scale > 0.0 {
                output.scale
            } else {
                1.0
            };
            let scaled = |pixels: u32| (f64::from(pixels) / scale).round() as u32;
            (scaled(output.current.width), scaled(output.current.height))
        })
    }

    /// Fits the columns to the windows (who is tiled, on which workspace)
    /// and gives every tiled window the place of its column. Returns the
    /// windows whose place changed.
    pub(super) fn arrange(&mut self) -> Vec<Window> {
        let mut tiled: BTreeMap<WorkspaceId, Vec<WindowId>> = BTreeMap::new();
        for window in &self.windows {
            if let (Some(workspace), false) = (window.workspace, window.state.floating) {
                tiled.entry(workspace).or_default().push(window.id);
            }
        }
        self.columns
            .retain(|workspace, _| tiled.contains_key(workspace));
        for (workspace, windows) in &tiled {
            self.columns.entry(*workspace).or_default().sync(windows);
        }
        let area = self.area();
        let mut changed = Vec::new();
        for window in &mut self.windows {
            let place = window
                .workspace
                .and_then(|workspace| self.columns.get(&workspace))
                .and_then(|columns| columns.place(window.id, area));
            if let (Some(place), false) = (place, window.state.floating)
                && window.geometry != Some(place)
            {
                window.geometry = Some(place);
                changed.push(window.clone());
            }
        }
        changed
    }

    pub(super) fn column_action(
        &mut self,
        id: WindowId,
        action: &WindowAction,
    ) -> Result<Vec<WmEvent>> {
        let index = self.window_index(id)?;
        let window = &self.windows[index];
        let workspace = window.workspace.filter(|_| !window.state.floating);
        let Some(workspace) = workspace else {
            return Err(AgentError::invalid_input(format!(
                "window {} is floating: only a tiled window has a column",
                id.0
            )));
        };
        self.arrange();
        let columns = self.columns.entry(workspace).or_default();
        match action {
            WindowAction::SetColumnWidth { proportion } => {
                check_proportion(*proportion)?;
                columns.set_column_width(id, *proportion);
            }
            WindowAction::SetWindowHeight { proportion } => {
                check_proportion(*proportion)?;
                columns.set_window_height(id, *proportion);
            }
            _ => {
                columns.consume_or_expel_left(id);
            }
        }
        Ok(self
            .arrange()
            .into_iter()
            .map(|window| WmEvent::WindowMoved { window })
            .collect())
    }
}
