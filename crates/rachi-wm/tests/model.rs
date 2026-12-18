//! The model: every type survives serde, the session has no titles, the
//! schemas are stable.

use rachi_wm::*;
use schemars::schema_for;

fn roundtrip<Value>(value: &Value)
where
    Value: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let text = serde_json::to_string(value).unwrap();
    let back: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(&back, value, "{text}");
}

fn window() -> Window {
    Window {
        id: WindowId(7),
        app_id: Some("alacritty".into()),
        title: Some("shell".into()),
        workspace: Some(WorkspaceId(2)),
        output: Some("DP-1".into()),
        geometry: Some(Rect {
            x: 1,
            y: 2,
            width: 300,
            height: 200,
        }),
        state: WindowState {
            focused: true,
            ..WindowState::default()
        },
        pid: Some(4242),
    }
}

fn mode() -> Mode {
    Mode {
        width: 1920,
        height: 1080,
        refresh_millihertz: 60_000,
    }
}

fn output() -> Output {
    Output {
        name: "DP-1".into(),
        make: "Acme".into(),
        model: "M1".into(),
        modes: vec![mode()],
        current: mode(),
        scale: 1.5,
        transform: Transform::Rotate90,
        position: Point { x: 0, y: 0 },
        enabled: true,
    }
}

fn workspace() -> Workspace {
    Workspace {
        id: WorkspaceId(2),
        name: Some("work".into()),
        output: Some("DP-1".into()),
        index: 2,
        active: true,
        windows: vec![WindowId(7)],
    }
}

fn session() -> WindowSession {
    WindowSession {
        schema_version: 1,
        windows: vec![SessionWindow {
            app_id: "alacritty".into(),
            command: Some(vec!["alacritty".into()]),
            workspace: Some("work".into()),
            output: None,
            mode: LayoutMode::Floating,
            geometry: Some(Rect {
                x: 0,
                y: 0,
                width: 10,
                height: 10,
            }),
        }],
    }
}

#[test]
fn model_roundtrip() {
    roundtrip(&workspace());
    roundtrip(&window());
    roundtrip(&output());
    roundtrip(&mode());
    for event in [
        WmEvent::WorkspaceChanged {
            workspace: workspace(),
        },
        WmEvent::WindowOpened { window: window() },
        WmEvent::WindowClosed { id: WindowId(7) },
        WmEvent::WindowFocused { id: None },
        WmEvent::WindowMoved { window: window() },
        WmEvent::OutputsChanged {
            outputs: vec![output()],
        },
        WmEvent::LayoutChanged {
            workspace: WorkspaceId(2),
            mode: LayoutMode::Tiling,
        },
        WmEvent::ConfigReloaded,
    ] {
        roundtrip(&event);
    }
    for target in [
        FocusTarget::Window(WindowId(1)),
        FocusTarget::Workspace(WorkspaceId(1)),
        FocusTarget::Output("DP-1".into()),
    ] {
        roundtrip(&target);
    }
    for action in [
        WindowAction::Close,
        WindowAction::MoveToWorkspace {
            workspace: WorkspaceId(3),
        },
        WindowAction::Fullscreen,
        WindowAction::Float,
        WindowAction::AlwaysOnTop,
        WindowAction::Pip,
        WindowAction::Scratchpad,
    ] {
        roundtrip(&action);
    }
    for mode in [
        LayoutMode::Scrolling,
        LayoutMode::Tiling,
        LayoutMode::Floating,
    ] {
        roundtrip(&mode);
    }
    roundtrip(&LayoutOpts {
        gaps: Some(4),
        ratio: Some(0.6),
        variant: Some(TilingVariant::Dwindle),
        ..LayoutOpts::default()
    });
    roundtrip(&session());
    roundtrip(&RestoreReport {
        restored: vec!["alacritty".into()],
        skipped: vec![SkippedWindow {
            app_id: "x".into(),
            reason: "timeout".into(),
        }],
    });
    roundtrip(&OutputsConfig {
        outputs: vec![OutputSetting {
            name: "DP-1".into(),
            scale: Some(2.0),
            ..OutputSetting::default()
        }],
    });
    roundtrip(&KeymapConfig {
        layouts: vec!["us".into(), "ru".into()],
        options: None,
    });
    roundtrip(&WmToml {
        text: "a = 1".into(),
        layouts: String::new(),
        ..Default::default()
    });
    roundtrip(&GeneratedConfig::default());
    roundtrip(&Issue {
        level: IssueLevel::Warning,
        message: "m".into(),
    });
    roundtrip(&SessionOpts::default());
    roundtrip(&SessionHandle(9));
}

#[test]
fn a_session_has_no_title_field() {
    let text = serde_json::to_string(&session()).unwrap();
    assert!(!text.contains("title"), "{text}");
    assert!(text.contains("\"schemaVersion\":1"), "{text}");
}

#[test]
fn layout_opts_omit_what_is_not_set() {
    assert_eq!(serde_json::to_string(&LayoutOpts::default()).unwrap(), "{}");
}

#[test]
fn the_schemas_of_the_model_are_stable() {
    insta::assert_json_snapshot!(serde_json::json!({
        "window": schema_for!(Window),
        "output": schema_for!(Output),
        "event": schema_for!(WmEvent),
        "layout_opts": schema_for!(LayoutOpts),
        "session": schema_for!(WindowSession),
    }));
}
