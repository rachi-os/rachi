//! Saving and restoring the windows of the in-memory compositor.
//! A window without an `app_id` is not saved; no title is ever saved.

use super::state::State;
use crate::compositor::Result;
use crate::model::{LayoutMode, WmEvent};
use crate::session::{RestoreReport, SessionWindow, SkippedWindow, WindowSession};

const SCHEMA_VERSION: u32 = 1;

impl State {
    pub(super) fn save_session(&self) -> WindowSession {
        let windows = self
            .windows
            .iter()
            .filter_map(|window| {
                let app_id = window.app_id.clone()?;
                let workspace = window.workspace.and_then(|id| self.workspace(id).ok());
                let floating = window.state.floating;
                Some(SessionWindow {
                    app_id,
                    command: None,
                    workspace: workspace.and_then(|state| state.name.clone()),
                    output: window.output.clone(),
                    mode: if floating {
                        LayoutMode::Floating
                    } else {
                        workspace.map_or(LayoutMode::Tiling, |state| state.mode)
                    },
                    geometry: window.geometry.filter(|_| floating),
                })
            })
            .collect();
        WindowSession {
            schema_version: SCHEMA_VERSION,
            windows,
        }
    }

    pub(super) fn restore_session(
        &mut self,
        session: &WindowSession,
    ) -> Result<(RestoreReport, Vec<WmEvent>)> {
        let mut report = RestoreReport::default();
        let mut events = Vec::new();
        for saved in &session.windows {
            let skip = |reason: String| SkippedWindow {
                app_id: saved.app_id.clone(),
                reason,
            };
            if saved.mode == LayoutMode::Scrolling {
                report
                    .skipped
                    .push(skip("the scrolling mode is not supported".into()));
                continue;
            }
            let workspace = match &saved.workspace {
                None => self.active,
                Some(name) => match self
                    .workspaces
                    .iter()
                    .find(|state| state.name.as_deref() == Some(name))
                {
                    Some(state) => state.id,
                    None => {
                        report
                            .skipped
                            .push(skip(format!("there is no workspace {name}")));
                        continue;
                    }
                },
            };
            let (id, opened) = self.open(workspace, Some(saved.app_id.clone()), None)?;
            events.extend(opened);
            if saved.mode == LayoutMode::Floating {
                let index = self.window_index(id)?;
                self.windows[index].state.floating = true;
                self.windows[index].geometry = saved.geometry;
            }
            report.restored.push(saved.app_id.clone());
        }
        Ok((report, events))
    }
}
