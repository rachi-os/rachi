import QtQuick
import Rachi.Ui

// The colours the modules of a bar draw with, by role. A module names a role and never a colour of the
// theme, so the bar (or one island of it) can be given another set of colours in one place: `ShellBar` holds
// one and hands it to every module. Off an island the values are the roles of the theme on the surface of
// D-005; `island` turns them into the roles of the black island of D-007, the same in both schemes, where the
// workspace in use is a light circle with dark text.
QtObject {
    property bool island: false
    property color primary: island ? Theme.color.island.primary : Theme.color.fg.primary
    property color secondary: island ? Theme.color.island.secondary : Theme.color.fg.secondary
    property color muted: island ? Theme.color.island.muted : Theme.color.fg.muted
    property color accent: island ? Theme.color.island.accent : Theme.color.accent.fg
    property color danger: island ? Theme.color.island.danger : Theme.color.status.danger.fg
    // The fill under the workspace in use, the text on it and the corner of its square.
    property color selected: island ? Theme.color.island.selected : Theme.color.state.selected
    property color selectedText: island ? Theme.color.island.selectedText : accent
    property real selectedRadius: island ? Theme.radius.full : Theme.radius.s
}
