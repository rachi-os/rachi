import QtQuick

Item {
    property var rows: []

    function total() {
        while (rows.length)
            rows.pop()
    }
}
