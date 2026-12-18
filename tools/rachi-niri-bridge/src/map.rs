//! niri-ipc types -> the model of 04.1, as pure functions.
//!
//! What niri does not say is not invented: a window has no `fullscreen` flag
//! in niri-ipc 26.4.0, so the model says `false` (an IPC gap, see README).
//! `idx` of a workspace is its `index`: its place on its output from 1.
//! Dropped on purpose: serials, physical size, VRR, custom-mode flag,
//! urgency of a workspace, the active window of a workspace, the
//! focus timestamp, the scrolling position, the window offset in its tile.

use std::collections::HashMap;

use niri_ipc as ipc;

use rachi_wm::{
    Mode, Output, Point, Rect, Transform, Window, WindowId, WindowState, Workspace, WorkspaceId,
};

pub fn transform(niri: ipc::Transform) -> Transform {
    match niri {
        ipc::Transform::Normal => Transform::Normal,
        ipc::Transform::_90 => Transform::Rotate90,
        ipc::Transform::_180 => Transform::Rotate180,
        ipc::Transform::_270 => Transform::Rotate270,
        ipc::Transform::Flipped => Transform::Flipped,
        ipc::Transform::Flipped90 => Transform::FlippedRotate90,
        ipc::Transform::Flipped180 => Transform::FlippedRotate180,
        ipc::Transform::Flipped270 => Transform::FlippedRotate270,
    }
}

pub fn mode(niri: &ipc::Mode) -> Mode {
    Mode {
        width: niri.width.into(),
        height: niri.height.into(),
        refresh_millihertz: niri.refresh_rate,
    }
}

/// One output. A disabled output has no current mode, position, scale or
/// transform in niri: its `current` is the preferred mode (else the first,
/// else 0x0@0), the rest is the neutral value, and `enabled` is `false`.
pub fn output(niri: &ipc::Output) -> Output {
    let modes: Vec<Mode> = niri.modes.iter().map(mode).collect();
    let current = niri
        .current_mode
        .and_then(|index| modes.get(index).copied())
        .or_else(|| {
            niri.modes
                .iter()
                .position(|candidate| candidate.is_preferred)
                .and_then(|index| modes.get(index).copied())
        })
        .or_else(|| modes.first().copied())
        .unwrap_or(Mode {
            width: 0,
            height: 0,
            refresh_millihertz: 0,
        });
    let (scale, transform, position) = match &niri.logical {
        Some(logical) => (
            logical.scale,
            self::transform(logical.transform),
            Point {
                x: logical.x,
                y: logical.y,
            },
        ),
        None => (1.0, Transform::Normal, Point { x: 0, y: 0 }),
    };
    Output {
        name: niri.name.clone(),
        make: niri.make.clone(),
        model: niri.model.clone(),
        modes,
        current,
        scale,
        transform,
        position,
        enabled: niri.current_mode.is_some() && niri.logical.is_some(),
    }
}

/// The outputs, sorted by name (niri sends a map).
pub fn outputs(niri: &HashMap<String, ipc::Output>) -> Vec<Output> {
    let mut all: Vec<Output> = niri.values().map(output).collect();
    all.sort_by(|left, right| left.name.cmp(&right.name));
    all
}

/// One workspace; its windows are the windows that name it, tiled ones in
/// column order first, then floating ones, ties by id.
pub fn workspace(niri: &ipc::Workspace, windows: &[ipc::Window]) -> Workspace {
    let mut own: Vec<&ipc::Window> = windows
        .iter()
        .filter(|window| window.workspace_id == Some(niri.id))
        .collect();
    own.sort_by_key(|window| {
        (
            window
                .layout
                .pos_in_scrolling_layout
                .unwrap_or((usize::MAX, usize::MAX)),
            window.id,
        )
    });
    Workspace {
        id: WorkspaceId(niri.id),
        name: niri.name.clone(),
        output: niri.output.clone(),
        index: u32::from(niri.idx),
        active: niri.is_active,
        windows: own.iter().map(|window| WindowId(window.id)).collect(),
    }
}

/// The workspaces, sorted by id.
pub fn workspaces(niri: &[ipc::Workspace], windows: &[ipc::Window]) -> Vec<Workspace> {
    let mut all: Vec<Workspace> = niri.iter().map(|each| workspace(each, windows)).collect();
    // Output by output (a workspace without one last), each in the order of its places.
    all.sort_by_key(|each| {
        (
            each.output.is_none(),
            each.output.clone(),
            each.index,
            each.id,
        )
    });
    all
}

/// One window. Its output is the output of its workspace; its geometry is the
/// tile (what the user sees as the window, borders included) in the view of
/// its workspace, rounded to logical pixels, and absent when niri gives no
/// position.
pub fn window(niri: &ipc::Window, workspaces: &[ipc::Workspace]) -> Window {
    let output = niri
        .workspace_id
        .and_then(|id| workspaces.iter().find(|candidate| candidate.id == id))
        .and_then(|found| found.output.clone());
    let geometry = niri.layout.tile_pos_in_workspace_view.map(|(x, y)| Rect {
        x: x.round() as i32,
        y: y.round() as i32,
        width: niri.layout.tile_size.0.round() as u32,
        height: niri.layout.tile_size.1.round() as u32,
    });
    Window {
        id: WindowId(niri.id),
        app_id: niri.app_id.clone(),
        title: niri.title.clone(),
        workspace: niri.workspace_id.map(WorkspaceId),
        output,
        geometry,
        state: WindowState {
            focused: niri.is_focused,
            fullscreen: false,
            floating: niri.is_floating,
            urgent: niri.is_urgent,
        },
        pid: niri.pid.and_then(|pid| u32::try_from(pid).ok()),
    }
}

/// The windows, sorted by id.
///
/// niri gives no view position for a tiled window, only its column and row
/// in the scrolling strip and its tile size. Such a window gets a place in
/// the strip instead: columns side by side in their order, each as wide as
/// its widest tile, tiles stacked in their row order, counted from the
/// strip's start. That keeps "same column", "above" and "wider" comparable
/// across windows of one workspace, which is what the layout code reads.
pub fn windows(niri: &[ipc::Window], workspaces: &[ipc::Workspace]) -> Vec<Window> {
    let mut all: Vec<Window> = niri
        .iter()
        .map(|each| {
            let mut mapped = window(each, workspaces);
            if mapped.geometry.is_none() {
                mapped.geometry = strip_place(each, niri);
            }
            mapped
        })
        .collect();
    all.sort_by_key(|each| each.id);
    all
}

/// The place of a tiled window in its workspace's strip, from the columns
/// and rows of every tiled window on that workspace.
fn strip_place(target: &ipc::Window, niri: &[ipc::Window]) -> Option<Rect> {
    let (column, row) = target.layout.pos_in_scrolling_layout?;
    let neighbours: Vec<&ipc::Window> = niri
        .iter()
        .filter(|other| other.workspace_id == target.workspace_id)
        .filter(|other| other.layout.pos_in_scrolling_layout.is_some())
        .collect();
    let column_width = |wanted: usize| {
        neighbours
            .iter()
            .filter(|other| {
                other.layout.pos_in_scrolling_layout.map(|place| place.0) == Some(wanted)
            })
            .map(|other| other.layout.tile_size.0)
            .fold(0.0_f64, f64::max)
    };
    let left: f64 = (1..column).map(column_width).sum();
    let top: f64 = neighbours
        .iter()
        .filter(|other| {
            other
                .layout
                .pos_in_scrolling_layout
                .is_some_and(|place| place.0 == column && place.1 < row)
        })
        .map(|other| other.layout.tile_size.1)
        .sum();
    Some(Rect {
        x: left.round() as i32,
        y: top.round() as i32,
        width: target.layout.tile_size.0.round() as u32,
        height: target.layout.tile_size.1.round() as u32,
    })
}
