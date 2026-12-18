import QtQml

// The notifications the shell knows (T63, D-008), as `rachi-notifyd` works them out: the view of
// `notify.view` (`take`), whole after every change, and the events of `notify.event` (`hear`). The shell does
// no work over the list: `items` (the history: the active ones and those that expired unanswered, newest
// first), `groups` (by program), `count`, `unread` and `urgent` (since the last `seen`), and `toasts` (the
// active ones that pop, oldest first; `pinned` while a critical one is among them) are the daemon's. An item: `id`, `app`, `summary`, `body`, `urgency`,
// `actions` ({ key, label }), `icon`, `at`, `active`.
//
// The rules of what pops (owner, 2026-12-18): low urgency never pops, it only counts; normal pops unless do
// not disturb held it (the daemon's `toast`); critical always pops and stays until it is answered.
// `arrived(item, pops)` says each one that came, `gone(id, kept)` each one that left the screen: `kept` when
// it only expired and stays in the history. The commands change nothing here: they are `asked` of the daemon
// (`NotifySource` sends them), and what changes comes back in the next view.
QtObject {
    id: list

    property bool known: false
    property bool dnd: false
    property var items: []
    property var groups: []
    property int count: 0
    property int unread: 0
    property bool urgent: false
    property var toasts: []
    property bool pinned: false
    // How many history sections are open now: the bell stays while one is.
    property int looking: 0

    signal arrived(var item, bool pops)
    signal gone(int id, bool kept)
    signal asked(string topic, var data)

    function set(on) { asked("notify.set_dnd", { on: on === true }) }
    function dismiss(id) { asked("notify.dismiss", { id: id }) }
    function invoke(id, key) { asked("notify.invoke_action", { id: id, key: key }) }
    function seen() { if (unread > 0) asked("notify.seen", {}) }
    function forget(id) { asked("notify.forget", { id: id }) }
    function clear() { asked("notify.clear", { active: true }) }

    function whole(view) {
        return view !== null && typeof view === "object" && typeof view.dnd === "boolean" && Array.isArray(view.items)
            && Array.isArray(view.groups) && Array.isArray(view.toasts)
    }

    function take(view) {
        known = whole(view)
        dnd = known && view.dnd
        groups = known ? view.groups : []
        toasts = known ? view.toasts : []
        pinned = known && view.pinned === true
        items = known ? view.items : []
        unread = known ? view.unread : 0
        urgent = known && view.urgent === true
        count = known ? view.count : 0
    }

    function item(notification) {
        const hints = notification.hints !== null && typeof notification.hints === "object" ? notification.hints : {}
        return {
            id: notification.id, app: String(notification.app), summary: String(notification.summary),
            body: String(notification.body), urgency: notification.urgency,
            actions: Array.isArray(notification.actions) ? notification.actions : [],
            icon: typeof hints["app-icon"] === "string" ? hints["app-icon"] : "",
            tone: typeof notification.tone === "number" ? notification.tone : 0, at: notification.shown_at, active: true
        }
    }

    function pops(item, toast) {
        return item.urgency === "critical" || (toast && item.urgency !== "low")
    }

    function hear(data) {
        if (data === null || typeof data !== "object")
            return
        if (data.type === "dnd_changed" && typeof data.on === "boolean")
            dnd = data.on
        else if (data.type === "posted" && data.notification) {
            const posted = item(data.notification)
            arrived(posted, pops(posted, data.toast === true))
        } else if (data.type === "closed" && typeof data.id === "number")
            gone(data.id, data.reason === "expired")
    }
}
