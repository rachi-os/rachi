import QtQuick

Item {
    property var rows: []

    function total() {
        let sum = 0
        for (const row of rows)
            sum += row
        return sum
    }
}
