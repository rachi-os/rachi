import QtQuick

Item {
    function names(rows) {
        return rows.map(row => row.name)
    }
}
