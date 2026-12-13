//! niri events -> `WmEvent`, by a translator that remembers what niri said.
//!
//! niri's stream starts with the whole state (`WorkspacesChanged`,
//! `WindowsChanged`) and then sends changes; a change names a window by its
//! new shape, so "opened" against "changed" is told by what was known.
//!
//! | niri | model |
//! |---|---|
//! | `WindowOpenedOrChanged`, unknown id | `WindowOpened` |
//! | `WindowOpenedOrChanged`, known id, model window differs | `WindowMoved` (any change: title, workspace, floating, geometry) |
//! | `WindowsChanged` | the same per window, `WindowClosed` for those missing |
//! | `WindowLayoutsChanged` | `WindowMoved` per window whose geometry changed |
//! | `WindowClosed` | `WindowClosed` |
//! | `WindowFocusChanged` (and a window that arrives focused) | `WindowFocused`, once per change |
//! | `WorkspacesChanged`, `WorkspaceActivated`, and any window event that changes the windows of a workspace | `WorkspaceChanged` per workspace whose model changed |
//! | `ConfigLoaded` without failure | `ConfigReloaded` |
//!
//! Not reported, because niri does not say it: output changes (no output
//! event in niri-ipc 26.4.0, so no `OutputsChanged`), the layout mode of a
//! workspace (niri has none, `LayoutChanged` belongs to layoutd), a deleted
//! workspace. Urgency, timestamps, keyboard layouts, overview, casts and
//! screenshots are dropped.

use std::collections::BTreeMap;

use niri_ipc as ipc;
use rachi_wm::{WindowId, WmEvent, Workspace, WorkspaceId};

use crate::map;

#[derive(Debug, Default)]
pub struct Translator {
    windows: BTreeMap<u64, ipc::Window>,
    workspaces: Vec<ipc::Workspace>,
    told_workspaces: BTreeMap<u64, Workspace>,
    focused: Option<u64>,
}

impl Translator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply(&mut self, event: ipc::Event) -> Vec<WmEvent> {
        let mut told = Vec::new();
        match event {
            ipc::Event::WorkspacesChanged { workspaces } => self.workspaces = workspaces,
            ipc::Event::WorkspaceActivated { id, .. } => self.activate(id),
            ipc::Event::WindowsChanged { windows } => self.replace_windows(windows, &mut told),
            ipc::Event::WindowOpenedOrChanged { window } => self.upsert(window, &mut told),
            ipc::Event::WindowClosed { id } => self.close(id, &mut told),
            ipc::Event::WindowFocusChanged { id } => self.focus(id, &mut told),
            ipc::Event::WindowLayoutsChanged { changes } => self.relayout(changes, &mut told),
            ipc::Event::ConfigLoaded { failed: false } => told.push(WmEvent::ConfigReloaded),
            _ => {}
        }
        told.extend(self.changed_workspaces());
        told
    }

    fn activate(&mut self, id: u64) {
        let Some(output) = self
            .workspaces
            .iter()
            .find(|workspace| workspace.id == id)
            .map(|workspace| workspace.output.clone())
        else {
            return;
        };
        for workspace in &mut self.workspaces {
            if workspace.output == output {
                workspace.is_active = workspace.id == id;
            }
        }
    }

    fn replace_windows(&mut self, windows: Vec<ipc::Window>, told: &mut Vec<WmEvent>) {
        let kept: Vec<u64> = windows.iter().map(|window| window.id).collect();
        let gone: Vec<u64> = self
            .windows
            .keys()
            .filter(|id| !kept.contains(id))
            .copied()
            .collect();
        for id in gone {
            self.close(id, told);
        }
        for window in windows {
            self.upsert(window, told);
        }
    }

    fn upsert(&mut self, mut window: ipc::Window, told: &mut Vec<WmEvent>) {
        let id = window.id;
        let now_focused = window.is_focused;
        if now_focused {
            for other in self.windows.values_mut() {
                other.is_focused = false;
            }
        }
        let known = self.windows.get(&id).map(|old| self.model(old));
        // Focus is told by `WindowFocused`; it is not a change of the window.
        window.is_focused = known.as_ref().map_or(now_focused, |old| old.state.focused);
        let new = self.model(&window);
        match known {
            None => told.push(WmEvent::WindowOpened { window: new }),
            Some(old) if old != new => told.push(WmEvent::WindowMoved { window: new }),
            Some(_) => {}
        }
        self.windows.insert(id, window);
        if now_focused {
            self.focus(Some(id), told);
        } else if self.focused == Some(id) {
            self.focus(None, told);
        }
    }

    fn close(&mut self, id: u64, told: &mut Vec<WmEvent>) {
        if self.windows.remove(&id).is_some() {
            told.push(WmEvent::WindowClosed { id: WindowId(id) });
        }
        if self.focused == Some(id) {
            self.focused = None;
        }
    }

    fn focus(&mut self, id: Option<u64>, told: &mut Vec<WmEvent>) {
        for window in self.windows.values_mut() {
            window.is_focused = Some(window.id) == id;
        }
        if self.focused != id {
            self.focused = id;
            told.push(WmEvent::WindowFocused {
                id: id.map(WindowId),
            });
        }
    }

    fn relayout(&mut self, changes: Vec<(u64, ipc::WindowLayout)>, told: &mut Vec<WmEvent>) {
        for (id, layout) in changes {
            let Some(old) = self.windows.get(&id).map(|window| self.model(window)) else {
                continue;
            };
            if let Some(window) = self.windows.get_mut(&id) {
                window.layout = layout;
            }
            let new = self.model(&self.windows[&id]);
            if old != new {
                told.push(WmEvent::WindowMoved { window: new });
            }
        }
    }

    fn model(&self, window: &ipc::Window) -> rachi_wm::Window {
        map::window(window, &self.workspaces)
    }

    fn changed_workspaces(&mut self) -> Vec<WmEvent> {
        let windows: Vec<ipc::Window> = self.windows.values().cloned().collect();
        let mut changed = Vec::new();
        for workspace in map::workspaces(&self.workspaces, &windows) {
            let WorkspaceId(id) = workspace.id;
            if self.told_workspaces.get(&id) != Some(&workspace) {
                self.told_workspaces.insert(id, workspace.clone());
                changed.push(WmEvent::WorkspaceChanged { workspace });
            }
        }
        changed
    }
}
