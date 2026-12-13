use super::*;

const AREA: (u32, u32) = (1000, 800);

fn ids(numbers: &[u64]) -> Vec<WindowId> {
    numbers.iter().map(|number| WindowId(*number)).collect()
}

fn columns_of(numbers: &[u64]) -> Columns {
    let mut columns = Columns::default();
    columns.sync(&ids(numbers));
    columns
}

#[test]
fn a_new_window_gets_its_own_column_at_the_right_end() {
    let columns = columns_of(&[1, 2, 3]);
    assert_eq!(columns.position(WindowId(1)), Some((0, 0)));
    assert_eq!(columns.position(WindowId(3)), Some((2, 0)));
    let place = columns.place(WindowId(2), AREA).expect("a tiled window");
    assert_eq!(
        place,
        Rect {
            x: 500,
            y: 0,
            width: 500,
            height: 800
        }
    );
}

#[test]
fn sync_forgets_what_left_and_drops_empty_columns() {
    let mut columns = columns_of(&[1, 2, 3]);
    columns.sync(&ids(&[1, 3]));
    assert_eq!(columns.position(WindowId(3)), Some((1, 0)));
    assert_eq!(columns.position(WindowId(2)), None);
}

#[test]
fn consume_joins_the_left_column_then_expel_makes_a_new_one() {
    let mut columns = columns_of(&[1, 2]);
    assert!(columns.consume_or_expel_left(WindowId(2)));
    assert_eq!(columns.position(WindowId(2)), Some((0, 1)));
    let lower = columns.place(WindowId(2), AREA).expect("tiled");
    assert_eq!((lower.y, lower.height), (400, 400));
    assert!(columns.consume_or_expel_left(WindowId(2)));
    assert_eq!(columns.position(WindowId(2)), Some((0, 0)));
    assert_eq!(columns.position(WindowId(1)), Some((1, 0)));
}

#[test]
fn the_leftmost_lone_window_has_nowhere_to_go() {
    let mut columns = columns_of(&[1, 2]);
    assert!(!columns.consume_or_expel_left(WindowId(1)));
}

#[test]
fn width_and_height_are_shares_of_the_area() {
    let mut columns = columns_of(&[1, 2]);
    columns.consume_or_expel_left(WindowId(2));
    columns.set_column_width(WindowId(1), 0.25);
    columns.set_window_height(WindowId(1), 0.75);
    let top = columns.place(WindowId(1), AREA).expect("tiled");
    let bottom = columns.place(WindowId(2), AREA).expect("tiled");
    assert_eq!((top.width, top.height), (250, 600));
    assert_eq!((bottom.y, bottom.height), (600, 200));
}

#[test]
fn proportions_outside_zero_to_one_are_invalid_input() {
    for bad in [0.0, -0.5, 1.5, f64::NAN] {
        let error = check_proportion(bad).expect_err("refused");
        assert_eq!(error.id(), "input.invalid");
    }
    assert!(check_proportion(1.0).is_ok());
}

#[test]
fn groups_make_the_columns_and_windows_come_back_in_strip_order() {
    let mut columns = Columns::from_groups(vec![ids(&[4]), ids(&[2, 7]), Vec::new()]);
    assert_eq!(columns.windows(), ids(&[4, 2, 7]));
    assert_eq!(columns.column_of(WindowId(7)), ids(&[2, 7]));
    columns.consume_or_expel_left(WindowId(2));
    assert_eq!(columns.windows(), ids(&[4, 2, 7]));
    assert_eq!(columns.column_of(WindowId(7)), ids(&[7]));
}
