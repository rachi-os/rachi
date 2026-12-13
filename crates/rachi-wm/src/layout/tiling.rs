//! The tiling model, master-stack (04.3): one master column of width
//! `master_ratio` and one stack column with every other window, the heights
//! of the stack equal. It is pure: events in, niri-level actions out.
//!
//! The model assumes how the compositor opens a window: in its own new
//! column at the right end of the strip, which is what niri does for the
//! focused last column. Everything else is asked with the actions below.
//!
//! Spec 04.3 does not say what a lone window gets; here the master alone
//! takes the full width, and gives the share back when the stack appears.

use crate::model::WindowId;

/// The master share when `layouts.toml` gives none or a bad one. The spec
/// example (04.2) uses 0.6; owner question 3 is open, so it is a placeholder.
pub const DEFAULT_MASTER_RATIO: f64 = 0.6;

/// What the runtime asks the compositor; the names are niri's actions
/// (`consume-or-expel-window-left`, `set-column-width`, `set-window-height`).
/// Proportions are shares of the output, in `(0, 1]`.
///
/// Only the left variant of consume-or-expel exists: master-stack never
/// needs the right one, and an action nobody emits is not modelled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TilingAction {
    /// Into the column on the left, or, from a column with more windows,
    /// out of it into a new column on the left.
    ConsumeOrExpelLeft { window: WindowId },
    /// The width of the column of `window`.
    SetColumnWidth { window: WindowId, proportion: f64 },
    /// The height of `window` inside its column.
    SetWindowHeight { window: WindowId, proportion: f64 },
}

/// The windows of one workspace in master-stack order: the master first,
/// then the stack top to bottom.
#[derive(Clone, Debug)]
pub struct MasterStack {
    ratio: f64,
    windows: Vec<WindowId>,
}

impl MasterStack {
    /// A ratio outside `(0, 1)` (or not a number) is replaced by
    /// [`DEFAULT_MASTER_RATIO`]; `layouts.toml` refuses it earlier.
    pub fn new(ratio: f64) -> Self {
        let ratio = if ratio > 0.0 && ratio < 1.0 {
            ratio
        } else {
            DEFAULT_MASTER_RATIO
        };
        Self {
            ratio,
            windows: Vec::new(),
        }
    }

    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// The windows, master first.
    pub fn windows(&self) -> Vec<WindowId> {
        self.windows.clone()
    }

    /// A window opened: the first is the master, any other joins the stack.
    /// A window already known changes nothing.
    pub fn open(&mut self, window: WindowId) -> Vec<TilingAction> {
        if self.windows.contains(&window) {
            return Vec::new();
        }
        self.windows.push(window);
        match self.windows.as_slice() {
            [only] => vec![set_width(*only, 1.0)],
            [master, stack] => vec![
                set_width(*master, self.ratio),
                set_width(*stack, 1.0 - self.ratio),
            ],
            _ => {
                let mut actions = vec![TilingAction::ConsumeOrExpelLeft { window }];
                actions.extend(self.equal_heights());
                actions
            }
        }
    }

    /// A window closed: closing the master promotes the first of the stack,
    /// closing a stack window only removes it. An unknown window changes
    /// nothing.
    pub fn close(&mut self, window: WindowId) -> Vec<TilingAction> {
        let Some(index) = self.windows.iter().position(|known| *known == window) else {
            return Vec::new();
        };
        self.windows.remove(index);
        match (index, self.windows.as_slice()) {
            (_, []) => Vec::new(),
            (_, [only]) => vec![set_width(*only, 1.0)],
            (0, [promoted, ..]) => {
                let mut actions = vec![
                    TilingAction::ConsumeOrExpelLeft { window: *promoted },
                    set_width(*promoted, self.ratio),
                ];
                actions.extend(self.equal_heights());
                actions
            }
            _ => self.equal_heights(),
        }
    }

    fn equal_heights(&self) -> Vec<TilingAction> {
        let stack = &self.windows[1..];
        let proportion = 1.0 / stack.len() as f64;
        stack
            .iter()
            .map(|window| TilingAction::SetWindowHeight {
                window: *window,
                proportion,
            })
            .collect()
    }
}

fn set_width(window: WindowId, proportion: f64) -> TilingAction {
    TilingAction::SetColumnWidth { window, proportion }
}

#[cfg(test)]
mod tests;
