//! The hooks of the host that no contract case reaches yet.

use rachi_shell_core::{Call, LauncherResult, MemShellHost, ShellHost};

#[test]
fn an_action_outside_the_registry_is_input_invalid() {
    let host = MemShellHost::new().with_actions(&["screenshot"]);
    host.run_action("screenshot").unwrap();
    let refused = host.run_action("made-up").unwrap_err();
    assert_eq!(refused.id(), "input.invalid");
    assert_eq!(host.calls(), [Call::RunAction("screenshot".to_owned())]);
}

#[test]
fn launcher_results_and_summon_are_recorded_in_order() {
    let host = MemShellHost::new();
    let result = LauncherResult {
        title: "Terminal".to_owned(),
        subtitle: String::new(),
        action_id: "summon.terminal".to_owned(),
    };
    host.show_launcher_results("term", std::slice::from_ref(&result))
        .unwrap();
    host.summon("terminal").unwrap();
    assert_eq!(
        host.calls(),
        [
            Call::ShowLauncherResults("term".to_owned(), vec![result]),
            Call::Summon("terminal".to_owned()),
        ]
    );
}
