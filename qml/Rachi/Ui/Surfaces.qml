pragma Singleton
import QtQuick

// Placeholder signature (05.2 open question 2): an in-window overlay for an anchor item.
// The host may replace the implementation; a component never creates a Window itself.
QtObject {
    property bool windowSurfaces: false

    function overlay(anchor, content) {
        return null
    }
}
