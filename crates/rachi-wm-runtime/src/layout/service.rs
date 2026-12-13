//! The service: the event loop that runs the model and applies its
//! decisions, and the requests of `layout.*`.
//!
//! The modes live here, in the model's state; they are not written to disk
//! (the persistent facts are the positions and `layouts.toml`). A restarted
//! daemon starts from the default mode of the model.

use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;

use crate::relay::{self, Timing};
use rachi_agent::AgentError;
use rachi_caps::wm;
use rachi_ipc::server::{Publisher, Reply, Request, Service};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use rachi_wm::layout::{State, on_event};
use rachi_wm::{Compositor, LayoutMode, Result, WmEvent, WorkspaceId};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::apply::apply;
use rachi_wm::layout::topics::{
    self, DEFAULT_JOURNAL_LINES, GetData, JournalData, JournalLine, SetData, WorkspaceMode,
};

/// The daemon as a service of `rachi-ipc`. Clones share everything.
#[derive(Clone)]
pub struct Layoutd {
    compositor: Arc<dyn Compositor>,
    state: Arc<Mutex<State>>,
    publisher: Arc<OnceLock<Publisher>>,
}

impl Layoutd {
    pub fn new(compositor: Arc<dyn Compositor>, state: Arc<Mutex<State>>) -> Self {
        Self {
            compositor,
            state,
            publisher: Arc::new(OnceLock::new()),
        }
    }

    /// Starts the loop of events: each is fed to the model, its mode changes
    /// go to `layout.mode`, its decisions to the compositor. The compositor
    /// is subscribed to before this returns.
    pub fn run_through(&self, publisher: &Publisher, timing: Timing) -> Result<()> {
        let _ = self.publisher.set(publisher.clone());
        let stream = self.compositor.events()?;
        self.adopt_what_is_there()?;
        let (daemon, compositor) = (self.clone(), Arc::clone(&self.compositor));
        thread::Builder::new()
            .name("layout-events".to_owned())
            .spawn(move || {
                relay::relay_events(
                    stream,
                    || compositor.events(),
                    |event| {
                        daemon.handle(event);
                        true
                    },
                    timing,
                );
            })
            .map(drop)
            .map_err(AgentError::internal)
    }

    /// The workspaces and windows that exist before the first event: the
    /// workspaces are learned (their rows apply) and every window is met as
    /// if it had just opened, so a tiling workspace tiles what is on it.
    fn adopt_what_is_there(&self) -> Result<()> {
        self.lock().learn_workspaces(&self.compositor.workspaces()?);
        for window in self.compositor.windows()? {
            self.handle(WmEvent::WindowOpened { window });
        }
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn handle(&self, event: WmEvent) {
        let changed = match &event {
            WmEvent::LayoutChanged { workspace, mode } => Some(WorkspaceMode {
                workspace: *workspace,
                mode: *mode,
            }),
            _ => None,
        };
        let decisions = on_event(&mut self.lock(), event);
        if let Some(change) = changed {
            self.announce(change);
        }
        for decision in decisions {
            if let Err(error) = apply(self.compositor.as_ref(), &decision.action) {
                let _ = writeln!(
                    std::io::stderr(),
                    "rachi-layoutd: {:?} ({}) was not applied: {error}",
                    decision.action,
                    decision.reason
                );
            }
        }
    }

    fn announce(&self, change: WorkspaceMode) {
        if let (Some(publisher), Ok(data)) = (self.publisher.get(), serde_json::to_value(change)) {
            let _ = publisher.publish(topics::MODE, data);
        }
    }

    /// The workspace asked for, or the active one when none is named.
    fn resolve(&self, asked: Option<WorkspaceId>) -> Result<WorkspaceId> {
        let workspaces = self.compositor.workspaces()?;
        match asked {
            Some(workspace) if workspaces.iter().any(|candidate| candidate.id == workspace) => {
                Ok(workspace)
            }
            Some(workspace) => Err(AgentError::invalid_input(format!(
                "workspace {} does not exist",
                workspace.0
            ))
            .detail("argument", "workspace")
            .detail("value", workspace.0.to_string())),
            None => workspaces
                .iter()
                .find(|candidate| candidate.active)
                .map(|candidate| candidate.id)
                .ok_or_else(|| {
                    AgentError::invalid_input("no workspace is active: name one")
                        .detail("argument", "workspace")
                }),
        }
    }

    fn workspace_mode(&self, asked: Option<WorkspaceId>) -> Result<WorkspaceMode> {
        let workspace = self.resolve(asked)?;
        Ok(WorkspaceMode {
            workspace,
            mode: self.lock().mode(workspace),
        })
    }

    fn list(&self) -> Result<Vec<WorkspaceMode>> {
        let state = self.lock();
        Ok(self
            .compositor
            .workspaces()?
            .iter()
            .map(|workspace| WorkspaceMode {
                workspace: workspace.id,
                mode: state.mode(workspace.id),
            })
            .collect())
    }

    /// Tiling is made of window actions (`consume_or_expel_left`,
    /// `set_column_width`, `set_window_height`); a compositor without
    /// `wm.window_actions` cannot be tiled by this daemon (code 6).
    fn set(&self, data: SetData) -> Result<WorkspaceMode> {
        if data.mode == LayoutMode::Tiling {
            self.compositor.require(wm::WINDOW_ACTIONS)?;
        }
        let change = WorkspaceMode {
            workspace: self.resolve(data.workspace)?,
            mode: data.mode,
        };
        if data.dry_run {
            return Ok(change);
        }
        self.handle(WmEvent::LayoutChanged {
            workspace: change.workspace,
            mode: change.mode,
        });
        Ok(change)
    }

    fn journal(&self, data: JournalData) -> Vec<JournalLine> {
        let state = self.lock();
        let lines: Vec<JournalLine> = state.journal().entries().map(JournalLine::from).collect();
        let last = data.last.unwrap_or(DEFAULT_JOURNAL_LINES);
        lines[lines.len().saturating_sub(last)..].to_vec()
    }

    fn answer(&self, request: &Request) -> Result<Value> {
        match request.topic.as_str() {
            topics::SET => json(&self.set(data_of(request)?)?),
            topics::GET => json(&self.workspace_mode(data_of::<GetData>(request)?.workspace)?),
            topics::LIST => json(&self.list()?),
            topics::JOURNAL => json(&self.journal(data_of(request)?)),
            other => Err(
                AgentError::invalid_input(format!("`{other}` is not a request"))
                    .detail("argument", "topic")
                    .detail("value", other),
            ),
        }
    }
}

fn json(value: &impl Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(AgentError::internal)
}

fn data_of<Data: DeserializeOwned>(request: &Request) -> Result<Data> {
    let data = if request.data.is_null() {
        Value::Object(serde_json::Map::new())
    } else {
        request.data.clone()
    };
    serde_json::from_value(data).map_err(|cause| {
        AgentError::invalid_input(format!("the data of `{}`: {cause}", request.topic))
            .detail("argument", format!("{}.data", request.topic))
            .detail("value", request.data.to_string())
    })
}

impl Service for Layoutd {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: topics::SERVICE.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            topics: topics::ALL
                .iter()
                .map(|topic| (*topic).to_owned())
                .collect(),
        }
    }

    fn request(&self, request: Request, reply: Reply) {
        reply.send(self.answer(&request));
    }

    fn state(&self, topic: &str) -> Option<Value> {
        match topic {
            topics::MODE => self.list().ok().and_then(|modes| json(&modes).ok()),
            _ => None,
        }
    }
}
