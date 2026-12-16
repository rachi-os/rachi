import QtQml

// The sections an island of the bar can open (D-007), by id, in the shape `Rachi.Ui.LiveIsland` reads:
// `order` (the ids, in the order they were registered) and `entries` (id to `{ name, icon, home, content }`).
// `home` is the island the section belongs to: "center", "end", "agents" or "notifications". A section is
// registered once, by whoever builds it; an island with no section registered for it does not open.
QtObject {
    id: sections

    property var order: []
    property var entries: ({})

    function has(id) {
        return entries[id] !== undefined
    }

    function register(id, name, icon, home, content) {
        if (has(id)) {
            console.warn("rachi-shell: the section " + id + " is registered twice; the first one stays")
            return false
        }
        const added = {}
        added[id] = { name: name, icon: icon, home: home, content: content }
        entries = Object.assign({}, entries, added)
        order = order.concat([id])
        return true
    }
}
