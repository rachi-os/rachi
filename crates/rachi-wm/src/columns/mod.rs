//! A strip of columns, the way niri holds tiled windows: the model behind the
//! column actions (`consume_or_expel_left`, `set_column_width`,
//! `set_window_height`) of the compositor in memory and of the fake niri.
//! It is pure and knows one workspace; a real compositor has its own.

use rachi_agent::AgentError;

use crate::model::{Rect, WindowId};

/// The width of a column that nobody sized.
pub const DEFAULT_COLUMN_WIDTH: f64 = 0.5;

/// A share of the area must be in `(0, 1]`; anything else is `input.invalid`.
pub fn check_proportion(proportion: f64) -> Result<(), AgentError> {
    if proportion > 0.0 && proportion <= 1.0 {
        Ok(())
    } else {
        Err(AgentError::invalid_input(format!(
            "a proportion is above 0 and at most 1, not {proportion}"
        )))
    }
}

#[derive(Clone, Debug)]
struct Column {
    windows: Vec<WindowId>,
    heights: Vec<f64>,
    width: f64,
}

impl Column {
    fn alone(window: WindowId) -> Self {
        Self {
            windows: vec![window],
            heights: vec![1.0],
            width: DEFAULT_COLUMN_WIDTH,
        }
    }

    fn equal_heights(&mut self) {
        self.heights = vec![1.0 / self.windows.len() as f64; self.windows.len()];
    }
}

#[derive(Clone, Debug, Default)]
pub struct Columns {
    columns: Vec<Column>,
}

impl Columns {
    /// A strip that holds `groups` as its columns, left to right, the
    /// windows of a column top to bottom.
    pub fn from_groups(groups: Vec<Vec<WindowId>>) -> Self {
        let columns = groups
            .into_iter()
            .filter(|windows| !windows.is_empty())
            .map(|windows| {
                let mut column = Column {
                    heights: Vec::new(),
                    windows,
                    width: DEFAULT_COLUMN_WIDTH,
                };
                column.equal_heights();
                column
            })
            .collect();
        Self { columns }
    }

    /// Every window, column by column, top to bottom.
    pub fn windows(&self) -> Vec<WindowId> {
        self.columns
            .iter()
            .flat_map(|column| column.windows.iter().copied())
            .collect()
    }

    /// The windows of the column of `window`, top to bottom.
    pub fn column_of(&self, window: WindowId) -> Vec<WindowId> {
        self.position(window)
            .map_or_else(Vec::new, |(column, _)| self.columns[column].windows.clone())
    }

    /// Makes the strip hold exactly the `tiled` windows: the ones gone leave
    /// (an emptied column with them), a new one opens in its own column at
    /// the right end.
    pub fn sync(&mut self, tiled: &[WindowId]) {
        for column in &mut self.columns {
            if column.windows.iter().any(|window| !tiled.contains(window)) {
                column.windows.retain(|window| tiled.contains(window));
                column.equal_heights();
            }
        }
        self.columns.retain(|column| !column.windows.is_empty());
        for window in tiled {
            if self.position(*window).is_none() {
                self.columns.push(Column::alone(*window));
            }
        }
    }

    /// The column and the place in it, both from 0.
    pub fn position(&self, window: WindowId) -> Option<(usize, usize)> {
        self.columns.iter().enumerate().find_map(|(column, found)| {
            found
                .windows
                .iter()
                .position(|candidate| *candidate == window)
                .map(|tile| (column, tile))
        })
    }

    /// Into the column on the left (at its bottom) when the window is alone
    /// in its column, else out of the column into a new one on its left.
    /// False where nothing could move: a lone window in the leftmost column.
    pub fn consume_or_expel_left(&mut self, window: WindowId) -> bool {
        let Some((column, tile)) = self.position(window) else {
            return false;
        };
        if self.columns[column].windows.len() > 1 {
            let source = &mut self.columns[column];
            source.windows.remove(tile);
            source.equal_heights();
            self.columns.insert(column, Column::alone(window));
            return true;
        }
        if column == 0 {
            return false;
        }
        self.columns.remove(column);
        let target = &mut self.columns[column - 1];
        target.windows.push(window);
        target.equal_heights();
        true
    }

    /// The width of the column of `window`, as a share of the area.
    pub fn set_column_width(&mut self, window: WindowId, proportion: f64) {
        if let Some((column, _)) = self.position(window) {
            self.columns[column].width = proportion;
        }
    }

    /// The height of `window` in its column; the others share the rest
    /// equally.
    pub fn set_window_height(&mut self, window: WindowId, proportion: f64) {
        let Some((column, tile)) = self.position(window) else {
            return;
        };
        let target = &mut self.columns[column];
        let others = target.windows.len() - 1;
        if others == 0 {
            return;
        }
        let rest = (1.0 - proportion).max(0.0) / others as f64;
        for (index, height) in target.heights.iter_mut().enumerate() {
            *height = if index == tile { proportion } else { rest };
        }
    }

    /// Where the window sits in an area of `area` pixels, from its corner.
    pub fn place(&self, window: WindowId, area: (u32, u32)) -> Option<Rect> {
        let (column, tile) = self.position(window)?;
        let (width, height) = (f64::from(area.0), f64::from(area.1));
        let left: f64 = self.columns[..column].iter().map(|each| each.width).sum();
        let found = &self.columns[column];
        let above: f64 = found.heights[..tile].iter().sum();
        Some(Rect {
            x: (left * width).round() as i32,
            y: (above * height).round() as i32,
            width: (found.width * width).round() as u32,
            height: (found.heights[tile] * height).round() as u32,
        })
    }
}

#[cfg(test)]
mod tests;
