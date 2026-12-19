use rachi_notify_core::{
    Action, CloseReason, DEFAULT_TIMEOUT_MS, Expire, Hint, Incoming, NotificationStore, Urgency,
    WRITE_DELAY_MS,
};
use rachi_paths::UserPaths;

fn user_paths(dir: &tempfile::TempDir) -> UserPaths {
    let home = dir.path().to_owned();
    UserPaths::from_lookup(|name| (name == "HOME").then(|| home.clone().into_os_string())).unwrap()
}

fn incoming(summary: &str) -> Incoming {
    Incoming {
        replaces_id: None,
        app: "app".to_owned(),
        summary: summary.to_owned(),
        body: String::new(),
        urgency: Urgency::Normal,
        actions: Vec::new(),
        expire: Expire::Default,
        hints: Default::default(),
    }
}

fn open(dir: &tempfile::TempDir) -> NotificationStore {
    let paths = user_paths(dir);
    NotificationStore::open(paths.notify_history_file(), 10).unwrap()
}

fn summaries<'a>(entries: impl Iterator<Item = &'a rachi_notify_core::Entry>) -> Vec<&'a str> {
    entries
        .map(|entry| entry.notification.summary.as_str())
        .collect()
}

#[test]
fn replaces_id_keeps_position() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = store.notify(incoming("one"), 0).unwrap();
    store.notify(incoming("two"), 1).unwrap();
    let mut again = incoming("one, new");
    again.replaces_id = Some(first.id);
    let posted = store.notify(again, 2).unwrap();
    assert!(posted.replaced);
    assert_eq!(posted.id, first.id);
    assert_eq!(summaries(store.active()), ["one, new", "two"]);
    assert_eq!(store.history().len(), 2);
}

#[test]
fn replaces_unknown_or_closed_id_makes_a_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = store.notify(incoming("one"), 0).unwrap();
    store.close(first.id, CloseReason::Dismissed, 1).unwrap();
    let mut again = incoming("again");
    again.replaces_id = Some(first.id);
    let posted = store.notify(again, 2).unwrap();
    assert!(!posted.replaced);
    assert_ne!(posted.id, first.id);
}

#[test]
fn replacing_restarts_the_expiry_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = store.notify(incoming("one"), 0).unwrap();
    let mut again = incoming("one");
    again.replaces_id = Some(first.id);
    store.notify(again, 4_000).unwrap();
    assert!(store.expire_due(DEFAULT_TIMEOUT_MS).unwrap().is_empty());
    assert_eq!(
        store.expire_due(4_000 + DEFAULT_TIMEOUT_MS).unwrap().len(),
        1
    );
}

#[test]
fn urgency_critical_never_expires_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let mut critical = incoming("disk");
    critical.urgency = Urgency::Critical;
    store.notify(critical, 0).unwrap();
    store.notify(incoming("normal"), 0).unwrap();
    let closed = store.expire_due(u64::MAX).unwrap();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].reason, CloseReason::Expired);
    assert_eq!(summaries(store.active()), ["disk"]);
    assert_eq!(store.next_deadline(), None);
}

/// Owner, 2026-12-18: a visible button always works, so one with actions waits for its answer; a time
/// the sender asked for still holds.
#[test]
fn one_with_actions_waits_for_its_answer_unless_the_sender_set_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let mut asking = incoming("asking");
    asking.actions = vec![Action {
        key: "open".to_owned(),
        label: "Open".to_owned(),
    }];
    let mut asking_timed = asking.clone();
    asking_timed.summary = "asking timed".to_owned();
    asking_timed.expire = Expire::After(1_000);
    store.notify(asking, 0).unwrap();
    store.notify(asking_timed, 0).unwrap();
    store.expire_due(u64::MAX).unwrap();
    assert_eq!(summaries(store.active()), ["asking"]);
}

#[test]
fn expire_timeout_rules() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let mut never = incoming("never");
    never.expire = Expire::Never;
    let mut timed = incoming("timed");
    timed.expire = Expire::from_wire(1_000);
    let mut critical_timed = incoming("critical timed");
    critical_timed.urgency = Urgency::Critical;
    critical_timed.expire = Expire::After(2_000);
    for item in [never, timed, critical_timed] {
        store.notify(item, 10).unwrap();
    }
    assert_eq!(Expire::from_wire(-1), Expire::Default);
    assert_eq!(Expire::from_wire(0), Expire::Never);
    assert_eq!(store.next_deadline(), Some(1_010));
    assert_eq!(store.expire_due(1_010).unwrap().len(), 1);
    assert_eq!(store.expire_due(2_010).unwrap().len(), 1);
    assert_eq!(summaries(store.active()), ["never"]);
}

#[test]
fn close_reasons_have_the_wire_codes() {
    let codes = [
        CloseReason::Expired,
        CloseReason::Dismissed,
        CloseReason::ClosedByCall,
        CloseReason::Undefined,
    ]
    .map(CloseReason::code);
    assert_eq!(codes, [1, 2, 3, 4]);
}

#[test]
fn close_reports_once_and_unknown_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let posted = store.notify(incoming("one"), 0).unwrap();
    let closed = store
        .close(posted.id, CloseReason::ClosedByCall, 1)
        .unwrap()
        .unwrap();
    assert_eq!(closed.reason, CloseReason::ClosedByCall);
    assert!(
        store
            .close(posted.id, CloseReason::Dismissed, 2)
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .close(999, CloseReason::Dismissed, 2)
            .unwrap()
            .is_none()
    );
}

#[test]
fn history_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let mut with_hint = incoming("one");
    with_hint
        .hints
        .insert("category".to_owned(), Hint::Text("email".to_owned()));
    let first = store.notify(with_hint, 0).unwrap();
    store.notify(incoming("two"), 1).unwrap();
    store.close(first.id, CloseReason::Dismissed, 2).unwrap();
    store.set_dnd(true).unwrap();
    let before = store.history().to_vec();
    drop(store);

    let mut reopened = open(&dir);
    assert_eq!(reopened.history(), before.as_slice());
    assert_eq!(summaries(reopened.active()), ["two"]);
    assert!(reopened.dnd());
    let next = reopened.notify(incoming("three"), 3).unwrap();
    assert!(next.id > first.id + 1, "ids continue after a restart");
}

#[test]
fn history_is_bounded_and_closed_entries_go_first() {
    let dir = tempfile::tempdir().unwrap();
    let paths = user_paths(&dir);
    let mut store = NotificationStore::open(paths.notify_history_file(), 3).unwrap();
    let keep = store.notify(incoming("active"), 0).unwrap();
    for index in 0..5 {
        let posted = store.notify(incoming(&format!("n{index}")), 1).unwrap();
        store.close(posted.id, CloseReason::Dismissed, 2).unwrap();
    }
    assert_eq!(store.history().len(), 3);
    assert!(store.active().any(|entry| entry.notification.id == keep.id));
    assert_eq!(summaries(store.history().iter()), ["active", "n3", "n4"]);
}

#[test]
fn dnd_holds_toasts_not_history() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    store.set_dnd(true).unwrap();
    let held = store.notify(incoming("quiet"), 0).unwrap();
    assert!(!held.toast);
    assert_eq!(store.toasts().count(), 0);
    assert_eq!(store.history().len(), 1);
    assert_eq!(store.active().count(), 1);
    store.set_dnd(false).unwrap();
    let shown = store.notify(incoming("loud"), 1).unwrap();
    assert!(shown.toast);
    assert_eq!(summaries(store.toasts()), ["loud"]);
    assert_eq!(store.history().len(), 2);
}

#[test]
fn clear_history_keeps_active() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let one = store.notify(incoming("one"), 0).unwrap();
    store.notify(incoming("two"), 0).unwrap();
    store.close(one.id, CloseReason::Dismissed, 1).unwrap();
    store.clear_history().unwrap();
    assert_eq!(summaries(store.history().iter()), ["two"]);
}

#[test]
fn forget_takes_one_closed_entry_and_keeps_it_away() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let one = store.notify(incoming("one"), 0).unwrap();
    let two = store.notify(incoming("two"), 0).unwrap();
    store.close(one.id, CloseReason::Expired, 1).unwrap();
    assert!(!store.forget(two.id).unwrap(), "an active one stays");
    assert!(store.forget(one.id).unwrap());
    assert!(!store.forget(one.id).unwrap());
    assert_eq!(summaries(store.history().iter()), ["two"]);
    assert_eq!(summaries(open(&dir).history().iter()), ["two"], "saved");
}

#[test]
fn corrupt_file_is_an_error_and_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let paths = user_paths(&dir);
    let file = paths.notify_history_file();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "not json").unwrap();
    assert!(NotificationStore::open(&file, 10).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "not json");
}

#[test]
fn newer_schema_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("history.json");
    std::fs::write(&file, r#"{"schemaVersion": 99}"#).unwrap();
    assert!(matches!(
        NotificationStore::open(&file, 10),
        Err(rachi_notify_core::StoreError::Newer(99))
    ));
}

#[test]
fn write_leaves_no_temp_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    store.notify(incoming("one"), 0).unwrap();
    let paths = user_paths(&dir);
    let names: Vec<_> = std::fs::read_dir(paths.notify_state_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["history.json"]);
}

#[test]
fn critical_bypasses_dnd() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    store.set_dnd(true).unwrap();
    let mut critical = incoming("disk is full");
    critical.urgency = Urgency::Critical;
    let posted = store.notify(critical, 0).unwrap();
    assert!(posted.toast);
    let quiet = store.notify(incoming("quiet"), 1).unwrap();
    assert!(!quiet.toast);
    assert_eq!(summaries(store.toasts()), ["disk is full"]);
    assert_eq!(store.history().len(), 2);
    assert!(!store.history()[0].held);
}

fn with_value(summary: &str, value: Hint) -> Incoming {
    let mut message = incoming(summary);
    message.hints.insert("value".to_owned(), value);
    message
}

fn stored_value(store: &NotificationStore) -> Option<u8> {
    store
        .active()
        .next()
        .and_then(|entry| entry.notification.progress())
}

#[test]
fn value_is_clamped_to_zero_to_one_hundred_and_a_non_integer_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    for (given, wanted) in [(-5, 0), (0, 0), (62, 62), (100, 100), (250, 100)] {
        store
            .notify(with_value("job", Hint::Int(given)), 0)
            .unwrap();
        let entry = store.history().last().unwrap();
        assert_eq!(entry.notification.progress(), Some(wanted));
        assert_eq!(
            entry.notification.hints.get("value"),
            Some(&Hint::Int(i64::from(wanted)))
        );
    }
    for odd in [Hint::Text("half".to_owned()), Hint::Bool(true)] {
        store.notify(with_value("job", odd), 0).unwrap();
        let entry = store.history().last().unwrap();
        assert_eq!(entry.notification.progress(), None);
        assert!(!entry.notification.hints.contains_key("value"));
    }
}

#[test]
fn a_progress_replacement_keeps_the_time_and_does_not_toast_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = store.notify(with_value("job", Hint::Int(10)), 100).unwrap();
    assert!(first.toast);
    let mut again = with_value("job", Hint::Int(40));
    again.replaces_id = Some(first.id);
    let posted = store.notify(again, 900).unwrap();
    assert!(posted.replaced);
    assert!(!posted.toast);
    let entry = store.active().next().unwrap();
    assert_eq!(entry.notification.shown_at, 100);
    assert_eq!(stored_value(&store), Some(40));
}

#[test]
fn a_replacement_that_gains_or_loses_value_toasts_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let plain = store.notify(incoming("job"), 0).unwrap();
    let mut with = with_value("job", Hint::Int(10));
    with.replaces_id = Some(plain.id);
    assert!(store.notify(with, 500).unwrap().toast);
    assert_eq!(store.active().next().unwrap().notification.shown_at, 500);
    let mut without = incoming("job");
    without.replaces_id = Some(plain.id);
    assert!(store.notify(without, 900).unwrap().toast);
    assert_eq!(store.active().next().unwrap().notification.shown_at, 900);
}

#[test]
fn a_progress_replacement_in_do_not_disturb_stays_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    store.set_dnd(true).unwrap();
    let first = store.notify(with_value("job", Hint::Int(1)), 0).unwrap();
    store.set_dnd(false).unwrap();
    let mut again = with_value("job", Hint::Int(2));
    again.replaces_id = Some(first.id);
    assert!(!store.notify(again, 10).unwrap().toast);
    assert!(store.toasts().next().is_none());
}

#[test]
fn a_default_timeout_waits_until_the_value_reaches_one_hundred() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = store.notify(with_value("job", Hint::Int(99)), 0).unwrap();
    assert_eq!(store.next_deadline(), None);
    assert!(store.expire_due(60_000).unwrap().is_empty());
    let mut done = with_value("job", Hint::Int(100));
    done.replaces_id = Some(first.id);
    store.notify(done, 70_000).unwrap();
    assert_eq!(store.next_deadline(), Some(70_000 + DEFAULT_TIMEOUT_MS));
    assert!(
        store
            .expire_due(70_000 + DEFAULT_TIMEOUT_MS - 1)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        store.expire_due(70_000 + DEFAULT_TIMEOUT_MS).unwrap().len(),
        1
    );
}

#[test]
fn an_explicit_time_is_kept_below_one_hundred() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let mut message = with_value("job", Hint::Int(5));
    message.expire = Expire::After(2_000);
    store.notify(message, 0).unwrap();
    assert_eq!(store.next_deadline(), Some(2_000));
}

fn value_on_disk(dir: &tempfile::TempDir) -> Option<u8> {
    open(dir)
        .history()
        .last()
        .and_then(|entry| entry.notification.progress())
}

fn summary_on_disk(dir: &tempfile::TempDir) -> String {
    open(dir)
        .history()
        .last()
        .unwrap()
        .notification
        .summary
        .clone()
}

fn step_of(id: u32, value: i64) -> Incoming {
    let mut message = with_value("job", Hint::Int(value));
    message.replaces_id = Some(id);
    message
}

#[test]
fn a_hundred_value_replacements_in_a_second_write_the_file_twice_at_most() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = store.notify(with_value("job", Hint::Int(0)), 0).unwrap();
    assert_eq!(value_on_disk(&dir), Some(0));
    for value in 1..=99 {
        store
            .notify(step_of(first.id, value), value as u64 * 10)
            .unwrap();
    }
    assert_eq!(stored_value(&store), Some(99));
    assert_eq!(
        value_on_disk(&dir),
        Some(0),
        "nothing was written in between"
    );
    assert_eq!(store.write_due_at(), Some(10 + WRITE_DELAY_MS));
    assert!(!store.flush_due(10 + WRITE_DELAY_MS - 1).unwrap());
    assert_eq!(value_on_disk(&dir), Some(0));
    assert!(store.flush_due(10 + WRITE_DELAY_MS).unwrap());
    assert_eq!(
        value_on_disk(&dir),
        Some(99),
        "the last value is in the file"
    );
    assert_eq!(store.write_due_at(), None);
    assert!(
        !store.flush_due(u64::MAX).unwrap(),
        "a clean store writes nothing"
    );
}

#[test]
fn flush_writes_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = store.notify(with_value("job", Hint::Int(0)), 0).unwrap();
    store.notify(step_of(first.id, 70), 5).unwrap();
    assert_eq!(value_on_disk(&dir), Some(0));
    assert!(store.flush().unwrap());
    assert_eq!(value_on_disk(&dir), Some(70));
    assert!(!store.flush().unwrap());
}

#[test]
fn a_change_of_anything_else_writes_at_once_with_the_pending_value() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = store.notify(with_value("job", Hint::Int(0)), 0).unwrap();
    store.notify(step_of(first.id, 30), 5).unwrap();
    let mut retitled = with_value("job, renamed", Hint::Int(31));
    retitled.replaces_id = Some(first.id);
    store.notify(retitled, 6).unwrap();
    assert_eq!(summary_on_disk(&dir), "job, renamed");
    assert_eq!(value_on_disk(&dir), Some(31));
    assert_eq!(store.write_due_at(), None);
}

#[test]
fn reaching_one_hundred_writes_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = store.notify(with_value("job", Hint::Int(0)), 0).unwrap();
    store.notify(step_of(first.id, 100), 5).unwrap();
    assert_eq!(value_on_disk(&dir), Some(100));
}

#[test]
fn closing_writes_what_was_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = store.notify(with_value("job", Hint::Int(0)), 0).unwrap();
    store.notify(step_of(first.id, 40), 5).unwrap();
    store.close(first.id, CloseReason::Dismissed, 6).unwrap();
    assert_eq!(value_on_disk(&dir), Some(40));
    assert_eq!(store.write_due_at(), None);
}
