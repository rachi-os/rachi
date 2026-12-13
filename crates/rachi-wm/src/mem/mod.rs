//! A compositor in memory, for tests: the layers above are tested against it,
//! not against a fake of one real compositor.
//!
//! It differs from niri on purpose, so that a caller cannot pass its tests by
//! knowing one compositor: it declares `layout.tiling`, `layout.floating`,
//! `layout.dwindle` and `wm.window_actions`, and nothing else; no scrolling,
//! blur, always-on-top, pip or scratchpad.

mod columns;
mod layout;
mod session;
mod setup;
mod state;

use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, MutexGuard};

use rachi_caps::wm;

use self::state::State;
use crate::compositor::{CONTRACT_VERSION, Caps, Compositor, EventStream, Result};
use crate::model::{
    FocusTarget, LayoutMode, LayoutOpts, Output, Window, WindowAction, WindowId, WmEvent,
    Workspace, WorkspaceId,
};
use crate::session::{RestoreReport, WindowSession};
use crate::setup::{
    GeneratedConfig, Issue, KeymapConfig, OutputsConfig, SessionHandle, SessionOpts, WmToml,
};

pub struct MemCompositor {
    state: Mutex<State>,
    subscribers: Mutex<Vec<Sender<Result<WmEvent>>>>,
}

impl Default for MemCompositor {
    fn default() -> Self {
        Self::new()
    }
}

impl MemCompositor {
    /// Two workspaces, `main` (active) and `second`, one output `MEM-1`, no windows.
    pub fn new() -> Self {
        Self::with_caps(Caps::of(&[
            wm::LAYOUT_TILING,
            wm::LAYOUT_FLOATING,
            wm::LAYOUT_DWINDLE,
            wm::WINDOW_ACTIONS,
            wm::OUTPUTS_CONFIG,
            wm::KEYMAP,
            wm::SESSION_RESTORE,
        ]))
    }

    /// The same compositor claiming only `caps`: the contract suite runs both
    /// branches of a capability on it.
    pub fn with_caps(caps: Caps) -> Self {
        Self {
            state: Mutex::new(State::new(caps)),
            subscribers: Mutex::new(Vec::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("the state of a test compositor")
    }

    fn send(&self, events: Vec<WmEvent>) {
        let mut subscribers = self.subscribers.lock().expect("the subscribers");
        for event in events {
            subscribers.retain(|subscriber| subscriber.send(Ok(event.clone())).is_ok());
        }
    }

    /// Runs one change and announces what it caused.
    fn change<Answer>(
        &self,
        change: impl FnOnce(&mut State) -> Result<(Answer, Vec<WmEvent>)>,
    ) -> Result<Answer> {
        let mut state = self.lock();
        let (answer, events) = change(&mut state)?;
        state.arrange();
        drop(state);
        self.send(events);
        Ok(answer)
    }

    fn announce(&self, change: impl FnOnce(&mut State) -> Result<Vec<WmEvent>>) -> Result<()> {
        self.change(|state| change(state).map(|events| ((), events)))
    }

    /// Opens a window on the active workspace and focuses it.
    pub fn spawn_window(&self, app_id: &str, title: &str) -> WindowId {
        let active = self.lock().active;
        self.spawn_window_on(active, app_id, title)
    }

    /// # Panics
    /// When there is no such workspace: a test names its own.
    pub fn spawn_window_on(&self, workspace: WorkspaceId, app_id: &str, title: &str) -> WindowId {
        self.change(|state| state.open(workspace, Some(app_id.to_owned()), Some(title.to_owned())))
            .expect("the workspace exists")
    }

    /// # Panics
    /// When there is no such window.
    pub fn close_window(&self, id: WindowId) {
        self.announce(|state| state.close(id))
            .expect("the window exists");
    }

    /// What `set_keymap` last set.
    pub fn keymap(&self) -> Vec<String> {
        self.lock().keymap.clone()
    }

    /// The mode and options `apply_layout` last set on a workspace.
    pub fn layout_of(&self, workspace: WorkspaceId) -> Option<(LayoutMode, LayoutOpts)> {
        let state = self.lock();
        let found = state.workspace(workspace).ok()?;
        Some((found.mode, found.opts.clone()))
    }

    /// The config the next `reload` reads.
    pub fn install_config(&self, config: GeneratedConfig) {
        self.lock().config = Some(config);
    }

    pub fn reload_count(&self) -> u32 {
        self.lock().reloads
    }

    pub fn running_sessions(&self) -> usize {
        self.lock().sessions.len()
    }
}

impl Compositor for MemCompositor {
    fn id(&self) -> &'static str {
        "mem"
    }

    fn caps(&self) -> Caps {
        self.lock().caps.clone()
    }

    fn contract(&self) -> u32 {
        CONTRACT_VERSION
    }

    fn workspaces(&self) -> Result<Vec<Workspace>> {
        Ok(self.lock().workspace_views())
    }

    fn windows(&self) -> Result<Vec<Window>> {
        Ok(self.lock().windows.clone())
    }

    fn outputs(&self) -> Result<Vec<Output>> {
        Ok(self.lock().outputs.clone())
    }

    fn events(&self) -> Result<EventStream> {
        let (sender, receiver) = mpsc::channel();
        self.subscribers
            .lock()
            .expect("the subscribers")
            .push(sender);
        Ok(Box::new(receiver.into_iter()))
    }

    fn focus(&self, target: FocusTarget) -> Result<()> {
        self.announce(|state| state.focus(target))
    }

    fn window_action(&self, window: WindowId, action: WindowAction) -> Result<()> {
        self.announce(|state| state.window_action(window, action))
    }

    fn apply_layout(
        &self,
        workspace: WorkspaceId,
        mode: LayoutMode,
        opts: &LayoutOpts,
    ) -> Result<()> {
        self.announce(|state| state.apply_layout(workspace, mode, opts))
    }

    fn set_outputs(&self, config: &OutputsConfig) -> Result<()> {
        self.require(wm::OUTPUTS_CONFIG)?;
        self.announce(|state| state.set_outputs(config))
    }

    fn set_keymap(&self, config: &KeymapConfig) -> Result<()> {
        self.require(wm::KEYMAP)?;
        self.lock().set_keymap(config)
    }

    fn generate_config(&self, source: &WmToml) -> Result<GeneratedConfig> {
        Ok(setup::generate(source))
    }

    fn validate_config(&self, config: &GeneratedConfig) -> Result<Vec<Issue>> {
        Ok(setup::validate(config))
    }

    fn reload(&self) -> Result<()> {
        self.announce(State::reload)
    }

    fn save_session(&self) -> Result<WindowSession> {
        self.require(wm::SESSION_RESTORE)?;
        Ok(self.lock().save_session())
    }

    fn restore_session(&self, session: &WindowSession) -> Result<RestoreReport> {
        self.require(wm::SESSION_RESTORE)?;
        self.change(|state| state.restore_session(session))
    }

    fn start_session(&self, opts: &SessionOpts) -> Result<SessionHandle> {
        Ok(self.lock().start_session(opts))
    }

    fn stop_session(&self, handle: SessionHandle) -> Result<()> {
        self.lock().stop_session(handle)
    }
}
