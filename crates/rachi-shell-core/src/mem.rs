//! `shell.mem`: a shell in memory that shows nothing and records every call.

use std::sync::{Mutex, MutexGuard};

use rachi_agent::AgentError;
use rachi_caps::{CapSet, shell};

use crate::host::{Result, ShellHost};
use crate::model::{Desktop, DesktopUpdate, LauncherResult, Notification, OsdEvent};

/// A call the host received, in the order it came.
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    ShowNotifications(Vec<Notification>),
    ShowNotification(Notification),
    DismissNotification(u32),
    ShowLauncherResults(String, Vec<LauncherResult>),
    ShowOsd(OsdEvent),
    UpdateDesktop(DesktopUpdate),
    RunAction(String),
    Summon(String),
}

#[derive(Default)]
struct State {
    calls: Vec<Call>,
    notifications: Vec<Notification>,
    osd: Vec<OsdEvent>,
    desktop: Desktop,
}

pub struct MemShellHost {
    caps: CapSet,
    actions: Vec<String>,
    state: Mutex<State>,
}

impl MemShellHost {
    /// A shell with all eight declared capabilities and no actions.
    pub fn new() -> Self {
        Self::with_caps(CapSet::of(&shell::ALL))
    }

    pub fn with_caps(caps: CapSet) -> Self {
        Self {
            caps,
            actions: Vec::new(),
            state: Mutex::default(),
        }
    }

    /// The ids of the action registry this host accepts.
    pub fn with_actions(mut self, actions: &[&str]) -> Self {
        self.actions = actions.iter().map(|action| (*action).to_owned()).collect();
        self
    }

    pub fn calls(&self) -> Vec<Call> {
        self.lock().calls.clone()
    }

    pub fn shown_notifications(&self) -> Vec<Notification> {
        self.lock().notifications.clone()
    }

    pub fn shown_osd(&self) -> Vec<OsdEvent> {
        self.lock().osd.clone()
    }

    pub fn desktop(&self) -> Desktop {
        self.lock().desktop.clone()
    }

    /// The shell process dies and starts again: nothing it showed or knew survives.
    pub fn restart(&self) {
        *self.lock() = State::default();
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("a test does not poison the lock")
    }
}

impl Default for MemShellHost {
    fn default() -> Self {
        Self::new()
    }
}

impl ShellHost for MemShellHost {
    fn id(&self) -> &str {
        "shell.mem"
    }

    fn caps(&self) -> &CapSet {
        &self.caps
    }

    fn show_notifications(&self, notifications: &[Notification]) -> Result<()> {
        let mut state = self.lock();
        state
            .calls
            .push(Call::ShowNotifications(notifications.to_vec()));
        state.notifications = notifications.to_vec();
        Ok(())
    }

    fn show_notification(&self, notification: &Notification) -> Result<()> {
        let mut state = self.lock();
        state
            .calls
            .push(Call::ShowNotification(notification.clone()));
        state
            .notifications
            .retain(|shown| shown.id != notification.id);
        state.notifications.push(notification.clone());
        Ok(())
    }

    fn dismiss_notification(&self, id: u32) -> Result<()> {
        self.lock().calls.push(Call::DismissNotification(id));
        Ok(())
    }

    fn show_launcher_results(&self, query: &str, results: &[LauncherResult]) -> Result<()> {
        self.lock().calls.push(Call::ShowLauncherResults(
            query.to_owned(),
            results.to_vec(),
        ));
        Ok(())
    }

    fn show_osd(&self, event: &OsdEvent) -> Result<()> {
        let mut state = self.lock();
        state.calls.push(Call::ShowOsd(event.clone()));
        state.osd.push(event.clone());
        Ok(())
    }

    fn update_desktop(&self, update: DesktopUpdate) -> Result<()> {
        let mut state = self.lock();
        state.calls.push(Call::UpdateDesktop(update.clone()));
        match update {
            DesktopUpdate::Workspaces(workspaces) => state.desktop.workspaces = workspaces,
            DesktopUpdate::Windows(windows) => state.desktop.windows = windows,
            DesktopUpdate::Outputs(outputs) => state.desktop.outputs = outputs,
        }
        Ok(())
    }

    fn run_action(&self, action_id: &str) -> Result<()> {
        if !self.actions.iter().any(|known| known == action_id) {
            return Err(AgentError::invalid_input(format!(
                "no action {action_id} in the registry"
            )));
        }
        self.lock()
            .calls
            .push(Call::RunAction(action_id.to_owned()));
        Ok(())
    }

    fn summon(&self, app_id: &str) -> Result<()> {
        self.lock().calls.push(Call::Summon(app_id.to_owned()));
        Ok(())
    }
}
