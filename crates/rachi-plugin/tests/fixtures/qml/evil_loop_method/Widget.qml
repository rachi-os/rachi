import QtQuick

Item {
    property var rows: []
    property var names: rows.map(row => row.name)
}
