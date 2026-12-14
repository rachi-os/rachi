pragma Singleton
import QtQuick

// Interface only: the host sets language and catalog (id -> string); a missing id returns the id.
QtObject {
    property string language
    property var catalog: ({})

    function t(id, args) {
        const text = catalog[id]
        if (text === undefined)
            return id
        return text.replace(/\{ \$(\w+) \}/g, (match, name) => args && args[name] !== undefined ? args[name] : match)
    }
}
