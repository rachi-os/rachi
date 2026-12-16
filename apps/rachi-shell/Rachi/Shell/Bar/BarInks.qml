import QtQuick
import Rachi.Ui

// The colours the modules of a bar draw with, by role. A module names a role and never a colour of the
// theme, so the bar (or one island of it) can be given another set of colours in one place: `ShellBar` holds
// one and hands it to every module. The values here are the roles of the theme on the surface of D-005.
QtObject {
    property color primary: Theme.color.fg.primary
    property color secondary: Theme.color.fg.secondary
    property color muted: Theme.color.fg.muted
    property color accent: Theme.color.accent.fg
    property color danger: Theme.color.status.danger.fg
    // The fill under the workspace in use.
    property color selected: Theme.color.state.selected
}
