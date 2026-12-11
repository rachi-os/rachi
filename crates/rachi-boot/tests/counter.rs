//! The boot counter over the names in its directory.

use proptest::prelude::*;
use rachi_boot::counter::{Counter, Start, TRIES, file_name};

fn read(names: &[&str]) -> Counter {
    Counter::read(names)
}

#[test]
fn a_missing_counter_starts_from_the_full_number() {
    let counter = read(&[]);
    assert_eq!(counter.file(), None);
    assert_eq!(counter.start(), Start::Counted { left: TRIES - 1 });
    assert_eq!(counter.confirmed(), Some(file_name(TRIES)));
}

#[test]
fn three_starts_are_counted_and_the_fourth_is_not() {
    let mut name = file_name(TRIES);
    for expected in (0..TRIES).rev() {
        let counter = Counter::read([&name]);
        assert_eq!(counter.start(), Start::Counted { left: expected });
        name = file_name(expected);
    }
    assert_eq!(Counter::read([&name]).start(), Start::Exhausted);
}

#[test]
fn a_confirmed_counter_is_not_written_again() {
    assert_eq!(read(&["current+3"]).confirmed(), None);
    assert_eq!(read(&["current+0"]).confirmed(), Some("current+3".into()));
}

#[test]
fn the_lowest_of_two_counts_and_the_other_goes() {
    let counter = read(&["current+3", "current+1"]);
    assert_eq!(counter.left, Some(1));
    assert_eq!(counter.stale, ["current+3"]);
}

#[test]
fn what_is_no_counter_goes_and_files_of_others_stay() {
    let counter = read(&[
        "current+x",
        "current+",
        "current+02",
        "current+-1",
        "readme",
    ]);
    assert_eq!(counter.left, None);
    assert_eq!(
        counter.stale,
        ["current+x", "current+", "current+02", "current+-1"]
    );
}

proptest! {
    #[test]
    fn a_start_never_gives_tries_back(values in prop::collection::btree_set(0u32..9, 0..5)) {
        let names: Vec<String> = values.iter().copied().map(file_name).collect();
        let counter = Counter::read(&names);
        let before = values.first().copied().unwrap_or(TRIES);
        prop_assert_eq!(counter.stale.len(), values.len().saturating_sub(1));
        match counter.start() {
            Start::Counted { left } => prop_assert_eq!(left + 1, before),
            Start::Exhausted => prop_assert_eq!(before, 0),
        }
    }

    #[test]
    fn any_names_are_read(names in prop::collection::vec("(current\\+)?.{0,12}", 0..6)) {
        let counter = Counter::read(&names);
        if let Some(file) = counter.file() {
            prop_assert!(names.contains(&file));
        }
    }
}
