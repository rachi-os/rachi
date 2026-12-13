//! The requests of the model -> niri-ipc requests, as pure functions.
//!
//! niri's window actions toggle; so do `Fullscreen` and `Float` of the model
//! (they say so), and map one to one. niri-ipc 26.4.0 does not say whether a
//! window is fullscreen, so no "set it to this state" can be made safe here
//! (README, IPC gaps). `MoveToWorkspace` keeps niri's own default: the focus
//! follows a focused window.

use niri_ipc::WorkspaceReferenceArg;
use niri_ipc::{Action, ConfiguredMode, ConfiguredPosition, ModeToSet, OutputAction};
use niri_ipc::{
    PositionChange, PositionToSet, Request, ScaleToSet, SizeChange, Transform as NiriTransform,
};
use rachi_agent::{AgentError, ids};
use rachi_wm::columns::check_proportion;
use rachi_wm::{
    FocusTarget, Mode, OutputSetting, OutputsConfig, Transform, WindowAction, WindowId,
};

type Result<T> = std::result::Result<T, AgentError>;

pub fn focus(target: &FocusTarget) -> Request {
    Request::Action(match target {
        FocusTarget::Window(window) => Action::FocusWindow { id: window.0 },
        FocusTarget::Workspace(workspace) => Action::FocusWorkspace {
            reference: WorkspaceReferenceArg::Id(workspace.0),
        },
        FocusTarget::Output(name) => Action::FocusMonitor {
            output: name.clone(),
        },
    })
}

/// niri's own reload of its config file (the current one, no new path).
pub fn reload() -> Request {
    Request::Action(Action::LoadConfigFile { path: None })
}

/// `always_on_top`, `pip` and `scratchpad` have no niri request: code 6.
pub fn window_action(window: WindowId, action: &WindowAction) -> Result<Request> {
    let id = Some(window.0);
    Ok(Request::Action(match action {
        WindowAction::Close => Action::CloseWindow { id },
        WindowAction::MoveToWorkspace { workspace } => Action::MoveWindowToWorkspace {
            window_id: id,
            reference: WorkspaceReferenceArg::Id(workspace.0),
            focus: true,
        },
        WindowAction::Fullscreen => Action::FullscreenWindow { id },
        WindowAction::Float => Action::ToggleWindowFloating { id },
        WindowAction::MoveFloating { x, y } => return Ok(move_floating(window, None, (*x, *y))),
        WindowAction::ConsumeOrExpelLeft => Action::ConsumeOrExpelWindowLeft { id },
        WindowAction::SetColumnWidth { proportion } => {
            check_proportion(*proportion)?;
            Action::SetColumnWidth {
                change: percent(*proportion),
            }
        }
        WindowAction::SetWindowHeight { proportion } => {
            check_proportion(*proportion)?;
            Action::SetWindowHeight {
                id,
                change: percent(*proportion),
            }
        }
        WindowAction::AlwaysOnTop => return unsupported("always_on_top"),
        WindowAction::Pip => return unsupported("pip"),
        WindowAction::Scratchpad => return unsupported("scratchpad"),
    }))
}

/// niri-ipc 26.4.0 `SizeChange::SetProportion` is a percent (`10%` parses to
/// `SetProportion(10.0)`), the model's proportion a share in `(0, 1]`.
fn percent(proportion: f64) -> SizeChange {
    SizeChange::SetProportion(proportion * 100.0)
}

/// Whether niri acts on the focused window only: `SetColumnWidth` has no id
/// (niri-ipc 26.4.0), so the caller focuses the window first.
pub fn acts_on_focus(action: &WindowAction) -> bool {
    matches!(action, WindowAction::SetColumnWidth { .. })
}

/// niri's `SetFixed` counts from the output's working area (the output less
/// the bars' exclusive zones), while the window's reported
/// `tile_pos_in_workspace_view` counts from the output's corner. When the
/// window's place is known the move is the difference (`AdjustFixed`), so it
/// ends where it was sent in the coordinates it is read in; only an unknown
/// place falls back to `SetFixed`.
pub fn move_floating(window: WindowId, from: Option<(f64, f64)>, to: (i32, i32)) -> Request {
    let (target_x, target_y) = (f64::from(to.0), f64::from(to.1));
    let (x, y) = match from {
        Some((from_x, from_y)) => (
            PositionChange::AdjustFixed(target_x - from_x),
            PositionChange::AdjustFixed(target_y - from_y),
        ),
        None => (
            PositionChange::SetFixed(target_x),
            PositionChange::SetFixed(target_y),
        ),
    };
    Request::Action(Action::MoveFloatingWindow {
        id: Some(window.0),
        x,
        y,
    })
}

fn unsupported(what: &str) -> Result<Request> {
    Err(AgentError::new(
        ids::MODULE_UNSUPPORTED,
        format!("wm.niri has no {what}: niri has nothing like it"),
    )
    .detail("module", "wm.niri"))
}

/// One request per field that is set, in one order: on, mode, scale,
/// transform, position, off. Nothing is sent if a field cannot be put to
/// niri (checked first); once sending has begun, a refusal leaves the
/// earlier requests applied (niri has no transaction).
pub fn outputs(config: &OutputsConfig) -> Result<Vec<Request>> {
    let mut requests = Vec::new();
    for setting in &config.outputs {
        for action in output_actions(setting)? {
            requests.push(Request::Output {
                output: setting.name.clone(),
                action,
            });
        }
    }
    Ok(requests)
}

fn output_actions(setting: &OutputSetting) -> Result<Vec<OutputAction>> {
    let mut actions = Vec::new();
    if setting.enabled == Some(true) {
        actions.push(OutputAction::On);
    }
    if let Some(mode) = &setting.mode {
        actions.push(OutputAction::Mode {
            mode: ModeToSet::Specific(configured_mode(&setting.name, mode)?),
        });
    }
    if let Some(scale) = setting.scale {
        actions.push(OutputAction::Scale {
            scale: ScaleToSet::Specific(scale),
        });
    }
    if let Some(transform) = setting.transform {
        actions.push(OutputAction::Transform {
            transform: niri_transform(transform),
        });
    }
    if let Some(position) = setting.position {
        actions.push(OutputAction::Position {
            position: PositionToSet::Specific(ConfiguredPosition {
                x: position.x,
                y: position.y,
            }),
        });
    }
    if setting.enabled == Some(false) {
        actions.push(OutputAction::Off);
    }
    Ok(actions)
}

fn configured_mode(output: &str, mode: &Mode) -> Result<ConfiguredMode> {
    let size = |value: u32| {
        u16::try_from(value).map_err(|_| {
            AgentError::invalid_input(format!(
                "{output}: {}x{} does not fit a niri mode",
                mode.width, mode.height
            ))
        })
    };
    Ok(ConfiguredMode {
        width: size(mode.width)?,
        height: size(mode.height)?,
        refresh: Some(f64::from(mode.refresh_millihertz) / 1000.0),
    })
}

/// The reverse of `map::transform`.
pub fn niri_transform(transform: Transform) -> NiriTransform {
    match transform {
        Transform::Normal => NiriTransform::Normal,
        Transform::Rotate90 => NiriTransform::_90,
        Transform::Rotate180 => NiriTransform::_180,
        Transform::Rotate270 => NiriTransform::_270,
        Transform::Flipped => NiriTransform::Flipped,
        Transform::FlippedRotate90 => NiriTransform::Flipped90,
        Transform::FlippedRotate180 => NiriTransform::Flipped180,
        Transform::FlippedRotate270 => NiriTransform::Flipped270,
    }
}
