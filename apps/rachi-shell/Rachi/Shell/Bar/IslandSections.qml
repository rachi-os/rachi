import QtQml

// The sections an island of the bar can open (D-007), by id, in the shape `Rachi.Ui.LiveIsland` reads:
// `order` (the ids, in the order they were registered) and `entries` (id to
// `{ name, icon, home, content, below, hidden }`). `home` is the island the section belongs to: "center", "end",
// "agents" or "notifications"; `below` puts its round button under the open central island; `hidden` gives it no round button: the shell opens it itself. A section is
// registered once, by whoever builds it; an island with no section registered for it does not open.
QtObject {
    id: sections

    property var order: []
    property var entries: ({})
    // The first section registered for each home: what an island opens when it is not told which.
    property var firstOf: ({})

    function has(id) {
        return entries[id] !== undefined
    }

    function register(id, name, icon, home, content, below, hidden) {
        if (has(id)) {
            console.warn("rachi-shell: the section " + id + " is registered twice; the first one stays")
            return false
        }
        const added = {}
        added[id] = { name: name, icon: icon, home: home, content: content, below: below === true, hidden: hidden === true }
        entries = Object.assign({}, entries, added)
        order = order.concat([id])
        lead(home, id)
        return true
    }

    function lead(home, id) {
        if (firstOf[home] !== undefined)
            return
        const first = {}
        first[home] = id
        firstOf = Object.assign({}, firstOf, first)
    }

    // Another name for a registered section: the catalog has changed.
    function rename(id, name) {
        if (!has(id))
            return
        const renamed = {}
        renamed[id] = Object.assign({}, entries[id], { name: name })
        entries = Object.assign({}, entries, renamed)
    }
}
