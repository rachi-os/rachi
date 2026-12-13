use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;

const EPSILON: f64 = 1e-9;

/// A window in the column simulator; `height` is `None` until the model sets it.
#[derive(Clone, Debug)]
struct Cell {
    window: WindowId,
    height: Option<f64>,
}

#[derive(Clone, Debug)]
struct Column {
    cells: Vec<Cell>,
    width: f64,
}

/// A strip of columns that behaves as niri does for the actions of the
/// model: a new window opens in its own column at the right end with the
/// default width, closing drops empty columns, consume-or-expel-left joins
/// the column on the left or, from a column with more windows, makes a new
/// column on the left.
#[derive(Default)]
struct Strip {
    columns: Vec<Column>,
}

impl Strip {
    fn open(&mut self, window: WindowId) {
        self.columns.push(Column {
            cells: vec![Cell {
                window,
                height: None,
            }],
            width: 0.5,
        });
    }

    fn close(&mut self, window: WindowId) {
        for column in &mut self.columns {
            column.cells.retain(|cell| cell.window != window);
        }
        self.columns.retain(|column| !column.cells.is_empty());
    }

    fn find(&self, window: WindowId) -> Option<(usize, usize)> {
        self.columns.iter().enumerate().find_map(|(index, column)| {
            column
                .cells
                .iter()
                .position(|cell| cell.window == window)
                .map(|row| (index, row))
        })
    }

    fn apply(&mut self, action: &TilingAction) {
        match *action {
            TilingAction::ConsumeOrExpelLeft { window } => {
                let Some((index, row)) = self.find(window) else {
                    return;
                };
                if self.columns[index].cells.len() > 1 {
                    let cell = self.columns[index].cells.remove(row);
                    self.columns.insert(
                        index,
                        Column {
                            cells: vec![cell],
                            width: 0.5,
                        },
                    );
                } else if index > 0 {
                    let column = self.columns.remove(index);
                    self.columns[index - 1].cells.extend(column.cells);
                }
            }
            TilingAction::SetColumnWidth { window, proportion } => {
                if let Some((index, _)) = self.find(window) {
                    self.columns[index].width = proportion;
                }
            }
            TilingAction::SetWindowHeight { window, proportion } => {
                if let Some((index, row)) = self.find(window) {
                    self.columns[index].cells[row].height = Some(proportion);
                }
            }
        }
    }

    fn windows(&self) -> BTreeSet<WindowId> {
        self.columns
            .iter()
            .flat_map(|column| column.cells.iter().map(|cell| cell.window))
            .collect()
    }
}

fn ids(range: std::ops::RangeInclusive<u64>) -> Vec<WindowId> {
    range.map(WindowId).collect()
}

fn width(window: u64, proportion: f64) -> TilingAction {
    TilingAction::SetColumnWidth {
        window: WindowId(window),
        proportion,
    }
}

fn height(window: u64, proportion: f64) -> TilingAction {
    TilingAction::SetWindowHeight {
        window: WindowId(window),
        proportion,
    }
}

fn expel(window: u64) -> TilingAction {
    TilingAction::ConsumeOrExpelLeft {
        window: WindowId(window),
    }
}

fn filled(ratio: f64, count: u64) -> MasterStack {
    let mut model = MasterStack::new(ratio);
    for id in 1..=count {
        model.open(WindowId(id));
    }
    model
}

#[test]
fn the_only_window_is_the_master_on_the_full_width() {
    let mut model = MasterStack::new(0.6);
    assert_eq!(model.open(WindowId(1)), vec![width(1, 1.0)]);
}

#[test]
fn the_second_window_makes_the_stack_beside_the_master() {
    let mut model = filled(0.6, 1);
    assert_eq!(model.open(WindowId(2)), vec![width(1, 0.6), width(2, 0.4)]);
}

#[test]
fn a_third_window_joins_the_stack_and_the_heights_are_equal() {
    let mut model = filled(0.6, 2);
    assert_eq!(
        model.open(WindowId(3)),
        vec![expel(3), height(2, 0.5), height(3, 0.5)]
    );
}

#[test]
fn closing_the_master_promotes_the_first_of_the_stack() {
    let mut model = filled(0.6, 4);
    assert_eq!(
        model.close(WindowId(1)),
        vec![expel(2), width(2, 0.6), height(3, 0.5), height(4, 0.5)]
    );
    assert_eq!(model.windows(), ids(2..=4));
}

#[test]
fn closing_the_master_over_one_stack_window_gives_it_the_full_width() {
    let mut model = filled(0.6, 2);
    assert_eq!(model.close(WindowId(1)), vec![width(2, 1.0)]);
}

#[test]
fn closing_a_stack_window_only_removes_it() {
    let mut model = filled(0.6, 4);
    assert_eq!(
        model.close(WindowId(3)),
        vec![height(2, 0.5), height(4, 0.5)]
    );
    assert_eq!(model.windows(), [WindowId(1), WindowId(2), WindowId(4)]);
}

#[test]
fn closing_the_last_stack_window_widens_the_master() {
    let mut model = filled(0.6, 2);
    assert_eq!(model.close(WindowId(2)), vec![width(1, 1.0)]);
}

#[test]
fn closing_the_last_window_and_unknown_windows_do_nothing() {
    let mut model = filled(0.6, 1);
    assert_eq!(model.close(WindowId(9)), vec![]);
    assert_eq!(model.close(WindowId(1)), vec![]);
    assert_eq!(model.open(WindowId(1)), vec![width(1, 1.0)]);
    assert_eq!(model.open(WindowId(1)), vec![]);
}

#[test]
fn a_ratio_outside_zero_and_one_falls_back_to_the_default() {
    for bad in [0.0, 1.0, -0.2, 1.5, f64::NAN] {
        assert_eq!(MasterStack::new(bad).ratio(), DEFAULT_MASTER_RATIO);
    }
}

fn check_invariants(model: &MasterStack, strip: &Strip) {
    let expected: BTreeSet<WindowId> = model.windows().into_iter().collect();
    assert_eq!(strip.windows(), expected, "every window is on the strip");
    let total: f64 = strip.columns.iter().map(|column| column.width).sum();
    assert!(total <= 1.0 + EPSILON, "widths sum {total} exceeds 1");
    let order = model.windows();
    let Some(master) = order.first() else {
        assert!(strip.columns.is_empty());
        return;
    };
    let first = &strip.columns[0];
    assert_eq!(
        first.cells.len(),
        1,
        "the master column holds only the master"
    );
    assert_eq!(first.cells[0].window, *master, "exactly one master, first");
    if order.len() == 1 {
        assert!(
            (first.width - 1.0).abs() < EPSILON,
            "the lone master is full width"
        );
        return;
    }
    assert_eq!(
        strip.columns.len(),
        2,
        "one master column and one stack column"
    );
    assert!((first.width - model.ratio()).abs() < EPSILON);
    let stack: Vec<WindowId> = strip.columns[1]
        .cells
        .iter()
        .map(|cell| cell.window)
        .collect();
    assert_eq!(stack, order[1..], "the stack keeps the open order");
    let heights: Vec<f64> = strip.columns[1]
        .cells
        .iter()
        .filter_map(|cell| cell.height)
        .collect();
    assert!(heights.iter().sum::<f64>() <= 1.0 + EPSILON);
    if stack.len() >= 2 {
        let equal = 1.0 / stack.len() as f64;
        assert!(heights.len() == stack.len());
        assert!(heights.iter().all(|share| (share - equal).abs() < EPSILON));
    }
}

proptest! {
    #[test]
    fn any_opens_and_closes_keep_the_invariants(
        ratio in 0.05f64..0.95,
        steps in proptest::collection::vec((any::<bool>(), any::<usize>()), 0..60),
    ) {
        let mut model = MasterStack::new(ratio);
        let mut strip = Strip::default();
        let mut next_id = 1;
        for (open, pick) in steps {
            let live = model.windows();
            let actions = if open || live.is_empty() {
                let window = WindowId(next_id);
                next_id += 1;
                strip.open(window);
                model.open(window)
            } else {
                let window = live[pick % live.len()];
                strip.close(window);
                model.close(window)
            };
            for action in &actions {
                strip.apply(action);
            }
            check_invariants(&model, &strip);
        }
    }
}
