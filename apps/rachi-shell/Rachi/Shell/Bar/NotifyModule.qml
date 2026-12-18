import QtQuick
import Rachi.Ui

// T63: the face of the notifications island (owner, 2026-12-18): a bell (a moon under do not disturb) with
// the count of what came since the section was last opened, in the colour of alarm while one of those is
// critical. As every quiet module (D-006) it is there only while it has something to say: something unread,
// do not disturb on, the history open (`looking`), or the stack of the placement `island` up, which grows
// from it (`stack`).
BarEntry {
    property var stack: null
    readonly property bool valid: live
    readonly property bool held: stack !== null && stack.placement === "island" && stack.showing
    readonly property int count: valid ? source.unread : 0
    readonly property string number: Number(count).toLocaleString(Qt.locale(I18n.language), "f", 0)

    shown: valid && (count > 0 || source.dnd || source.looking > 0 || held)
    icon: valid && source.dnd ? "moon" : "bell"
    ink: valid && source.urgent ? inks.danger : inks.secondary
    label: count > 0 ? number : ""
    accessibleName: I18n.t(valid && source.urgent ? "bar-notify-urgent-name" : "bar-notify-name", { count: number })
}
