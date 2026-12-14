import QtQuick

Item {
    function total(values) {
        let sum = 0
        for (const value of values)
            sum += value
        return sum
    }
}
