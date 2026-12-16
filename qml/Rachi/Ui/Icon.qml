import QtQuick

// 24.28: one icon of the set (`IconSet`, Lucide, D-003) by name, at a token size, in the colour of a role.
// The component reads no file: the set is a generated part of the module. A name the set does not have is
// drawn as the set's replacement icon in the warning colour and reported by `missing`.
Item {
    id: icon

    enum Size { S, M, L }
    enum Tone { Inherit, Muted, Accent, Danger }
    enum Mirror { Auto, On, Off }

    property string name
    property int size: Icon.M
    property int tone: Icon.Inherit
    property int mirror: Icon.Auto
    // What `Inherit` draws with: the parent binds the colour of its text here (QML has no inherited colour).
    property color color: Theme.color.fg.primary
    property bool decorative: true
    property string accessibleName

    signal missing(string name)

    readonly property bool known: IconSet.documents[name] !== undefined
    readonly property real extent: size === Icon.S ? Theme.component.icon.size.s
        : size === Icon.L ? Theme.component.icon.size.l : Theme.component.icon.size.m
    readonly property color roleInk: tone === Icon.Muted ? Theme.color.fg.muted
        : tone === Icon.Accent ? Theme.color.accent.fg
        : tone === Icon.Danger ? Theme.color.status.danger.fg : color
    readonly property color ink: known ? roleInk : Theme.color.status.warning.fg
    readonly property bool directional: mirror === Icon.On || (mirror === Icon.Auto && IconSet.directional[name] === true)
    readonly property bool mirrored: directional && LayoutMirroring.enabled
    readonly property string document: IconSet.documents[known ? name : IconSet.missing]
    readonly property alias source: picture.source
    readonly property alias status: picture.status

    function report() {
        if (IconSet.documents[icon.name] === undefined)
            icon.missing(icon.name)
    }

    implicitWidth: extent
    implicitHeight: extent
    width: implicitWidth
    height: implicitHeight

    Accessible.role: Accessible.Graphic
    Accessible.name: accessibleName
    Accessible.ignored: decorative

    onNameChanged: report()
    Component.onCompleted: report()

    Image {
        id: picture

        anchors.fill: parent
        sourceSize: Qt.size(icon.extent, icon.extent)
        source: "data:image/svg+xml;utf8," + encodeURIComponent(
            icon.document.replace(IconSet.ink, Qt.rgba(icon.ink.r, icon.ink.g, icon.ink.b, 1).toString()))
        mirror: icon.mirrored
        opacity: icon.ink.a
    }
}
