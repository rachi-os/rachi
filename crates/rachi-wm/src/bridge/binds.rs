//! The `binds { ... }` block of niri, one line per bind of the model
//! (spec 04.3, the table of the niri adapter).

use std::fmt::Write;

use rachi_agent::AgentError;
use rachi_config::{Action, Arg, Bind, Chord};

use crate::compositor::Result;

/// The block, from the binds of `wm.toml` that are on.
pub fn block(binds: &[(Chord, &Bind)]) -> Result<String> {
    let mut text = String::from("binds {\n");
    for (chord, bind) in binds {
        text.push_str(&line(chord, bind)?);
    }
    text.push_str("}\n");
    Ok(text)
}

fn line(chord: &Chord, bind: &Bind) -> Result<String> {
    let mut line = format!("    {}", chord_text(chord));
    if !bind.repeat {
        line.push_str(" repeat=false");
    }
    if let Some(cooldown) = bind.cooldown_ms {
        let _ = write!(line, " cooldown-ms={cooldown}");
    }
    if bind.locked {
        line.push_str(" allow-when-locked=true");
    }
    if let Some(title) = &bind.title {
        let _ = write!(line, " hotkey-overlay-title={}", quoted(title)?);
    }
    let _ = writeln!(line, " {{ {}; }}", node(bind)?);
    Ok(line)
}

fn chord_text(chord: &Chord) -> String {
    chord
        .to_string()
        .split('+')
        .map(|word| match word {
            "Super" => "Mod",
            "WheelUp" => "WheelScrollUp",
            "WheelDown" => "WheelScrollDown",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn node(bind: &Bind) -> Result<String> {
    let Some(action) = bind.action else {
        let words = bind
            .command
            .iter()
            .map(|word| quoted(word))
            .collect::<Result<Vec<_>>>()?;
        return Ok(format!("spawn {}", words.join(" ")));
    };
    let arg = bind.arg.as_ref();
    Ok(match action {
        Action::WindowWidth => format!("set-column-width {}", quoted(&text_of(arg))?),
        Action::WindowHeight => format!("set-window-height {}", quoted(&text_of(arg))?),
        Action::WorkspaceFocus => format!("focus-workspace {}", text_of(arg)),
        Action::WindowToWorkspace => format!("move-window-to-workspace {}", text_of(arg)),
        Action::WindowSendToWorkspace => {
            format!("move-window-to-workspace {} focus=false", text_of(arg))
        }
        other => plain(other).to_owned(),
    })
}

fn text_of(arg: Option<&Arg>) -> String {
    match arg {
        Some(Arg::Number(number)) => number.to_string(),
        Some(Arg::Text(text)) => text.clone(),
        None => String::new(),
    }
}

/// The niri action of an action that takes no argument. The three that take
/// one are made in [`node`], so they are not matched here.
fn plain(action: Action) -> &'static str {
    match action {
        Action::KeysShow => "show-hotkey-overlay",
        Action::SessionQuit => "quit",
        Action::ScreenshotArea => "screenshot",
        Action::WindowClose => "close-window",
        Action::WindowFullscreen => "fullscreen-window",
        Action::WindowMaximize => "maximize-column",
        Action::WindowFloat => "toggle-window-floating",
        Action::WindowTabbed => "toggle-column-tabbed-display",
        Action::FocusLeft => "focus-column-left",
        Action::FocusRight => "focus-column-right",
        Action::FocusUp => "focus-window-up",
        Action::FocusDown => "focus-window-down",
        Action::WindowMoveLeft => "move-column-left",
        Action::WindowMoveRight => "move-column-right",
        Action::WindowMoveUp => "move-window-up",
        Action::WindowMoveDown => "move-window-down",
        Action::WindowConsumeOrExpelLeft => "consume-or-expel-window-left",
        Action::WindowConsumeOrExpelRight => "consume-or-expel-window-right",
        Action::MonitorFocusNext => "focus-monitor-next",
        Action::MonitorFocusPrevious => "focus-monitor-previous",
        Action::WindowToMonitorLeft => "move-column-to-monitor-left",
        Action::WindowToMonitorRight => "move-column-to-monitor-right",
        Action::WindowToMonitorUp => "move-column-to-monitor-up",
        Action::WindowToMonitorDown => "move-column-to-monitor-down",
        Action::WorkspaceToMonitorLeft => "move-workspace-to-monitor-left",
        Action::WorkspaceToMonitorRight => "move-workspace-to-monitor-right",
        Action::WorkspaceToMonitorUp => "move-workspace-to-monitor-up",
        Action::WorkspaceToMonitorDown => "move-workspace-to-monitor-down",
        Action::WorkspaceNext => "focus-workspace-down",
        Action::WorkspacePrevious => "focus-workspace-up",
        Action::WorkspaceLast => "focus-workspace-previous",
        Action::WindowWidth
        | Action::WindowHeight
        | Action::WorkspaceFocus
        | Action::WindowToWorkspace
        | Action::WindowSendToWorkspace => "",
    }
}

/// A kdl string: `\` and `"` escaped, a control character refused.
fn quoted(text: &str) -> Result<String> {
    if text.chars().any(char::is_control) {
        return Err(AgentError::invalid_input(format!(
            "wm.toml: {text:?} has a control character, which a bind cannot carry"
        )));
    }
    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}
