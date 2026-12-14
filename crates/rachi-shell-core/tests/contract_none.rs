//! The contract of the empty state: no implementation of the kind `shell` enabled.

use rachi_caps::{CapSet, shell};
use rachi_shell_core::contract::{NONE_CASES, NoneFixture, run_all_none};
use rachi_shell_core::{Consumer, Degradation, degradation};

fn case(name: &str) {
    NONE_CASES
        .iter()
        .find(|(found, _)| *found == name)
        .expect("the case exists")
        .1(&NoneFixture::none());
}

#[test]
fn none_bar_commands_are_code_6() {
    case("none_bar_commands_are_code_6");
}

#[test]
fn none_keeps_tools_and_lock_contract() {
    case("none_keeps_tools_and_lock_contract");
}

#[test]
fn none_hides_what_needs_the_shell() {
    case("none_hides_what_needs_the_shell");
}

#[test]
fn every_none_case_passes() {
    run_all_none(&NoneFixture::none());
}

#[test]
fn a_shell_with_the_caps_loses_nothing() {
    let caps = CapSet::of(&shell::ALL);
    for consumer in Consumer::ALL {
        assert_eq!(
            degradation(consumer, &caps),
            Degradation::Works,
            "{consumer:?}"
        );
    }
}

#[test]
fn a_shell_without_the_bar_degrades_the_bar_consumers_only() {
    let caps = CapSet::of(&shell::ALL).without(shell::BAR);
    assert_eq!(
        degradation(Consumer::BarCommands, &caps),
        Degradation::Code6
    );
    assert_eq!(
        degradation(Consumer::SnapshotBadge, &caps),
        Degradation::HiddenWithFallbacks
    );
    assert_eq!(degradation(Consumer::KitQml, &caps), Degradation::Works);
}
