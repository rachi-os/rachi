import QtQml
import Rachi.Ui

// What raises the events of the central island in the shell (D-007): the changes of the sources of the bar
// that exist today. `sources` is the object `ShellBar` reads.
// - `timer`: the countdown ended (a press then opens the section "timer");
// - `volume`: the volume of the output changed or was muted, whoever changed it (a key, a program): a level
//   that passes;
// - `charging`: the charger was plugged in; `battery-low`: the battery fell to `low` percent while not
//   charging, said once when the level is crossed;
// - `device`: a Bluetooth device became connected (`joined` of the Bluetooth source): its name, and the
//   charge of its battery when it tells one (the mockup), else that it is connected; the icon by what it is.
// - `notification-<id>`: a notification that pops (`notify`, the rules are `NotifyList`'s), when notifications
//   come through the centre (`placement` "center", the default of `bar.notifications`): its summary and the
//   first line of its text for 4 s, one at a time, never dropped as a passing event; a press opens the section
//   "notifications". A critical one, or one with actions, is not here: it opens the central island
//   (`NotifyStage`). One the user
//   answered or the program took back leaves the face and the queue; one that expired is still shown.
// A source that appears (the shell starts, a service comes back) raises nothing: its first reading is not a
// change, so the sources are listened to only once they are `settled`.
IslandEvents {
    id: events

    property var sources: null
    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var timer: live("timer")
    readonly property var volume: live("volume")
    readonly property var battery: live("battery")
    readonly property var bluetooth: live("bluetooth")
    readonly property var notify: live("notify")
    property string placement: "center"
    readonly property int noticeStay: 4000
    readonly property var deviceIcons: ({ headphones: "headphones", keyboard: "keyboard", mouse: "mouse" })
    readonly property int low: 20
    property bool settled: false

    readonly property bool ended: timer !== null && timer.ended === true
    readonly property real loud: volume !== null && Number.isFinite(volume.percent) ? Math.round(volume.percent) : NaN
    readonly property bool mute: volume !== null && volume.muted === true
    readonly property real charge: battery !== null && Number.isFinite(battery.percent) ? Math.round(battery.percent) : NaN
    readonly property bool charging: battery !== null && battery.charging === true
    // The last readings, to tell a change from a first reading and a level crossed from one already under.
    property real heard: NaN
    property real charged: NaN

    function live(name) {
        const source = has ? sources[name] : null
        return source !== null && source !== undefined && typeof source === "object" && source.available === true ? source : null
    }

    function digits(percent) {
        return Number(percent).toLocaleString(Qt.locale(I18n.language), "f", 0)
    }

    function number(percent) {
        return I18n.t("bar-percent", { percent: digits(percent) })
    }

    function said(kind, icon, title, detail, section, alarm) {
        raise({ kind: kind, icon: icon, title: title, detail: detail, level: -1, number: "", name: title + ", " + detail,
            section: section, passing: false, alarm: alarm })
    }

    function sound() {
        const name = mute ? I18n.t("bar-volume-muted-name") : I18n.t("bar-volume-name", { percent: digits(loud) })
        raise({ kind: "volume", icon: mute ? "volume-x" : "volume-2", title: "", detail: "", level: mute ? 0 : loud,
            number: number(loud), name: name, section: "", passing: true, alarm: false })
    }

    function settle() {
        settled = false
        Qt.callLater(events.arm)
    }

    function arm() {
        heard = loud
        charged = charge
        settled = true
    }

    function device(name, kind, charge) {
        const icon = typeof deviceIcons[kind] === "string" ? deviceIcons[kind] : "bluetooth"
        said("device", icon, name, charge >= 0 ? number(charge) : I18n.t("bar-event-device-detail"), "", false)
    }

    property Connections devices: Connections {
        target: events.bluetooth
        ignoreUnknownSignals: true
        function onJoined(name, kind, charge) {
            if (events.settled)
                events.device(name, kind, charge)
        }
    }

    function notice(item) {
        const line = item.body.split("\n")[0]
        const title = item.summary !== "" ? item.summary : item.app
        raise({ kind: "notification-" + item.id, icon: "bell", title: title, detail: line, level: -1, number: "",
            name: item.app + ", " + title + (line !== "" ? ", " + line : ""), section: "notifications", passing: false,
            alarm: false, stay: noticeStay })
    }

    property Connections notices: Connections {
        target: events.notify
        ignoreUnknownSignals: true
        function onArrived(item, pops) {
            if (events.placement === "center" && pops && item.urgency !== "critical" && item.actions.length === 0)
                events.notice(item)
        }
        function onGone(id, kept) {
            if (!kept)
                events.withdraw("notification-" + id)
        }
    }

    onTimerChanged: settle()
    onVolumeChanged: settle()
    onBatteryChanged: settle()
    Component.onCompleted: settle()

    onEndedChanged: {
        if (settled && ended)
            said("timer", "timer", I18n.t("bar-event-timer-title"), I18n.t("bar-event-timer-detail"), "timer", false)
    }
    onLoudChanged: {
        const before = heard
        heard = loud
        if (settled && Number.isFinite(before) && Number.isFinite(loud) && before !== loud)
            sound()
    }
    onMuteChanged: {
        if (settled && Number.isFinite(loud))
            sound()
    }
    onChargingChanged: {
        if (settled && charging)
            said("charging", "battery-charging", I18n.t("bar-event-battery-title"),
                I18n.t("bar-event-charging-detail", { percent: number(charge) }), "", false)
    }
    onChargeChanged: {
        const before = charged
        charged = charge
        if (settled && !charging && before > low && charge <= low)
            said("battery-low", "battery-low", I18n.t("bar-event-battery-title"),
                I18n.t("bar-event-low-detail", { percent: number(charge) }), "", true)
    }
}
