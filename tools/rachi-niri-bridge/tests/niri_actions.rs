//! The requests of the model as niri-ipc requests; compared as the JSON niri would read.

use niri_ipc::Request;
use rachi_niri_bridge::actions;
use rachi_wm::{
    FocusTarget, Mode, OutputSetting, OutputsConfig, Point, Transform, WindowAction, WindowId,
    WorkspaceId,
};
use serde_json::{Value, json};

fn wire(request: &Request) -> Value {
    serde_json::to_value(request).unwrap()
}

#[test]
fn niri_actions_map_to_ipc() {
    let window = WindowId(7);
    let table: [(&str, Request, Value); 13] = [
        (
            "focus window",
            actions::focus(&FocusTarget::Window(WindowId(3))),
            json!({"Action": {"FocusWindow": {"id": 3}}}),
        ),
        (
            "focus workspace",
            actions::focus(&FocusTarget::Workspace(WorkspaceId(4))),
            json!({"Action": {"FocusWorkspace": {"reference": {"Id": 4}}}}),
        ),
        (
            "focus output",
            actions::focus(&FocusTarget::Output("DP-1".into())),
            json!({"Action": {"FocusMonitor": {"output": "DP-1"}}}),
        ),
        (
            "close",
            actions::window_action(window, &WindowAction::Close).unwrap(),
            json!({"Action": {"CloseWindow": {"id": 7}}}),
        ),
        (
            "move to workspace",
            actions::window_action(
                window,
                &WindowAction::MoveToWorkspace {
                    workspace: WorkspaceId(2),
                },
            )
            .unwrap(),
            json!({"Action": {"MoveWindowToWorkspace": {
                "window_id": 7, "reference": {"Id": 2}, "focus": true
            }}}),
        ),
        (
            "fullscreen toggles",
            actions::window_action(window, &WindowAction::Fullscreen).unwrap(),
            json!({"Action": {"FullscreenWindow": {"id": 7}}}),
        ),
        (
            "float toggles",
            actions::window_action(window, &WindowAction::Float).unwrap(),
            json!({"Action": {"ToggleWindowFloating": {"id": 7}}}),
        ),
        (
            "a move from an unknown place sets a fixed position",
            actions::window_action(window, &WindowAction::MoveFloating { x: 40, y: -5 }).unwrap(),
            json!({"Action": {"MoveFloatingWindow": {
                "id": 7, "x": {"SetFixed": 40.0}, "y": {"SetFixed": -5.0}
            }}}),
        ),
        (
            "consume or expel takes the window id",
            actions::window_action(window, &WindowAction::ConsumeOrExpelLeft).unwrap(),
            json!({"Action": {"ConsumeOrExpelWindowLeft": {"id": 7}}}),
        ),
        (
            "a column width is a percent (niri reads 30%), of the focused column",
            actions::window_action(window, &WindowAction::SetColumnWidth { proportion: 0.3 })
                .unwrap(),
            json!({"Action": {"SetColumnWidth": {"change": {"SetProportion": 30.0}}}}),
        ),
        (
            "a window height is a percent and takes the window id",
            actions::window_action(window, &WindowAction::SetWindowHeight { proportion: 0.5 })
                .unwrap(),
            json!({"Action": {"SetWindowHeight": {"id": 7, "change": {"SetProportion": 50.0}}}}),
        ),
        (
            "a move from a known place is the difference",
            actions::move_floating(window, Some((100.0, 130.0)), (40, 60)),
            json!({"Action": {"MoveFloatingWindow": {
                "id": 7, "x": {"AdjustFixed": -60.0}, "y": {"AdjustFixed": -70.0}
            }}}),
        ),
        (
            "an output switched off",
            actions::outputs(&OutputsConfig {
                outputs: vec![OutputSetting {
                    name: "DP-2".into(),
                    enabled: Some(false),
                    ..OutputSetting::default()
                }],
            })
            .unwrap()
            .remove(0),
            json!({"Output": {"output": "DP-2", "action": "Off"}}),
        ),
    ];
    for (case, request, expected) in table {
        assert_eq!(wire(&request), expected, "{case}");
    }
}

#[test]
fn a_window_action_niri_has_no_equivalent_for_is_code_6() {
    for action in [
        WindowAction::AlwaysOnTop,
        WindowAction::Pip,
        WindowAction::Scratchpad,
    ] {
        let error = actions::window_action(WindowId(1), &action).unwrap_err();
        assert_eq!(error.id(), "module.unsupported", "{action:?}");
        assert_eq!(error.code(), rachi_agent::ExitCode::Unsupported);
    }
}

#[test]
fn an_outputs_config_is_a_request_per_setting_in_a_fixed_order() {
    let config = OutputsConfig {
        outputs: vec![
            OutputSetting {
                name: "HDMI-A-1".into(),
                mode: Some(Mode {
                    width: 2560,
                    height: 1440,
                    refresh_millihertz: 59_951,
                }),
                scale: Some(1.5),
                transform: Some(Transform::FlippedRotate90),
                position: Some(Point { x: 1920, y: -10 }),
                enabled: Some(true),
            },
            OutputSetting {
                name: "eDP-1".into(),
                ..OutputSetting::default()
            },
        ],
    };
    let requests: Vec<Value> = actions::outputs(&config)
        .unwrap()
        .iter()
        .map(wire)
        .collect();
    let output = |action: Value| json!({"Output": {"output": "HDMI-A-1", "action": action}});
    assert_eq!(
        requests,
        vec![
            output(json!("On")),
            output(json!({"Mode": {"mode": {"Specific": {
                "width": 2560, "height": 1440, "refresh": 59.951
            }}}})),
            output(json!({"Scale": {"scale": {"Specific": 1.5}}})),
            output(json!({"Transform": {"transform": "Flipped90"}})),
            output(json!({"Position": {"position": {"Specific": {"x": 1920, "y": -10}}}})),
        ]
    );
}

#[test]
fn a_mode_niri_cannot_hold_is_refused_before_anything_is_sent() {
    let config = OutputsConfig {
        outputs: vec![OutputSetting {
            name: "DP-1".into(),
            mode: Some(Mode {
                width: 100_000,
                height: 1,
                refresh_millihertz: 60_000,
            }),
            ..OutputSetting::default()
        }],
    };
    let error = actions::outputs(&config).unwrap_err();
    assert_eq!(error.id(), "input.invalid");
}

#[test]
fn a_proportion_outside_zero_to_one_never_reaches_niri() {
    for bad in [0.0, -0.1, 1.01, f64::NAN] {
        for action in [
            WindowAction::SetColumnWidth { proportion: bad },
            WindowAction::SetWindowHeight { proportion: bad },
        ] {
            let error = actions::window_action(WindowId(7), &action).unwrap_err();
            assert_eq!(error.id(), "input.invalid");
        }
    }
}
