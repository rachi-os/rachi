import QtQuick

// 24.14: a small mark on a carrier: a count in a capsule, or a dot. Not interactive: it takes no input and no
// focus, a click goes through to the carrier. The number comes from outside; a value that is not a count
// hides the mark and is reported. No `component.badge.*` value is decided yet, so every size is an existing
// token: the height is space.xl (s) or space.xl + space.xs (m), the dot space.s or space.m, the text
// caption or bodyS, the shape radius.full.
Item {
    id: badge

    enum Kind { Count, Dot }
    enum Tone { Neutral, Accent, Success, Warning, Danger }
    enum Size { S, M }

    property int kind: Badge.Count
    property int value: 0
    // The largest number shown; above it the text is the `badge-over-max` message. 0: no limit.
    property int max: 0
    property bool hideZero: true
    property int tone: Badge.Neutral
    property int size: Badge.M
    property string accessibleName

    readonly property bool valid: value >= 0
    readonly property bool shown: kind === Badge.Dot || (valid && (value > 0 || !hideZero))
    readonly property color fill: tone === Badge.Accent ? Theme.color.accent.bg
        : tone === Badge.Success ? Theme.color.status.success.bg
        : tone === Badge.Warning ? Theme.color.status.warning.bg
        : tone === Badge.Danger ? Theme.color.status.danger.bg
        : kind === Badge.Dot ? Theme.color.fg.muted : Theme.color.bg.overlay // a dot has no text to carry it
    readonly property color ink: tone === Badge.Neutral ? Theme.color.fg.primary : Theme.color.fg.onAccent
    readonly property real capsule: size === Badge.S ? Theme.space.xl : Theme.space.xl + Theme.space.xs
    readonly property real dot: size === Badge.S ? Theme.space.s : Theme.space.m
    readonly property real padding: size === Badge.S ? Theme.space.xs : Theme.space.s
    readonly property string number: Number(value).toLocaleString(Qt.locale(I18n.language), "f", 0)
    readonly property string limit: Number(max).toLocaleString(Qt.locale(I18n.language), "f", 0)
    // The name a screen reader gets: the one given, or the exact number (never the shortened text).
    readonly property string spoken: accessibleName.length > 0 || kind === Badge.Dot ? accessibleName : number
    readonly property alias label: caption

    function check() {
        if (value < 0)
            console.warn("Badge: value " + value + " is not a count")
    }

    implicitHeight: !shown ? 0 : kind === Badge.Dot ? dot : capsule
    implicitWidth: !shown ? 0 : kind === Badge.Dot ? dot
        : caption.text.length === 1 ? capsule // a circle in every font, also where a digit is wide
        : Math.max(capsule, Math.ceil(caption.implicitWidth) + padding + padding)
    width: implicitWidth
    height: implicitHeight
    visible: shown

    Accessible.role: Accessible.StaticText
    Accessible.name: spoken

    onValueChanged: check()
    Component.onCompleted: check()

    Rectangle {
        anchors.fill: parent
        radius: Theme.radius.full
        color: badge.fill
    }

    Text {
        id: caption

        anchors.centerIn: parent
        visible: badge.kind === Badge.Count
        text: badge.max > 0 && badge.value > badge.max ? I18n.t("badge-over-max", { max: badge.limit }) : badge.number
        color: badge.ink
        font.family: Theme.type.family.sans
        font.pixelSize: badge.size === Badge.S ? Theme.type.size.caption : Theme.type.size.bodyS
        font.weight: Theme.type.weight.medium
    }
}
