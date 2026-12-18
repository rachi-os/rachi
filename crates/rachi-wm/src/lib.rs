//! The window-manager layer: one trait for every compositor.
//!
//! Callers are written against [`Compositor`]; which compositor stands behind
//! it is the business of the module that implements it.

mod adapter;
pub mod bridge;
pub mod columns;
mod compositor;
pub mod contract;
pub mod layout;
mod mem;
mod model;
mod session;
mod setup;

pub use adapter::{Adapter, adapter};
pub use compositor::{CONTRACT_VERSION, Caps, Compositor, EventStream, Result, check_contract};
pub use mem::MemCompositor;
pub use model::{
    FocusTarget, LayoutMode, LayoutOpts, Mode, Output, Point, Rect, TilingVariant, Transform,
    Window, WindowAction, WindowId, WindowState, WmEvent, Workspace, WorkspaceId,
};
pub use session::{RestoreReport, SessionWindow, SkippedWindow, WindowSession};
pub use setup::{
    GeneratedConfig, Issue, IssueLevel, KeymapConfig, OutputSetting, OutputsConfig, SessionHandle,
    SessionOpts, ShellEffects, UserLayout, UserLayouts, WmToml,
};
