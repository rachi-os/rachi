pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// D-007: the section "music" of the central island, over the media source of the bar (`sources.media`: the
// MPRIS player of 19.1). The cover (only a picture the player has as a local file; never fetched), the title
// and the artist, the bars; the position and the length when the player gives a length; and the buttons the
// player can do: shuffle, previous, play or pause, next. The queue is left out: the source has no track
// list. A press asks the player; the section follows the player. While the section is there it is counted in
// `watchers` of the source, which reads the position only then. Without a player one line says so.
Item {
    id: section

    property var sources: null

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var media: has && sources.media !== null && sources.media !== undefined
        && typeof sources.media === "object" && sources.media.available === true ? sources.media : null
    readonly property bool nothing: media === null || media.has !== true
    readonly property bool timed: !nothing && Number.isFinite(media.length) && media.length > 0 && Number.isFinite(media.position)
    readonly property int minute: 60
    readonly property int tens: 10
    property var watched: null

    function clock(seconds) {
        const whole = Math.max(0, Math.floor(seconds))
        return Math.floor(whole / minute) + ":" + (whole % minute < tens ? "0" : "") + whole % minute
    }

    // Counted in the source that is read now, and out of the one before.
    function watch(source) {
        if (watched === source)
            return
        if (watched !== null)
            watched.watchers -= 1
        watched = source
        if (watched !== null)
            watched.watchers += 1
    }

    onMediaChanged: watch(media)
    Component.onCompleted: watch(media)
    Component.onDestruction: watch(null)

    implicitHeight: nothing ? empty.implicitHeight : rows.implicitHeight

    // A round button of the row under the track.
    component Transport: Rectangle {
        id: transport

        property string icon
        property bool large: false
        property bool on: false
        // It cannot be pressed now: the player has no such track or no such command.
        property bool dim: false
        property string accessibleName

        signal pressed()

        width: Theme.component.island.buttonSize
        height: Theme.component.island.buttonSize
        radius: height >> 1
        color: on ? Theme.color.island.raised : hover.hovered ? Theme.color.island.hover : "transparent"
        border.width: activeFocus ? Theme.component.barPanel.border.width + Theme.component.barPanel.border.width : 0
        border.color: Theme.color.island.focus
        activeFocusOnTab: true

        Accessible.role: Accessible.Button
        Accessible.name: accessibleName
        Accessible.onPressAction: pressed()
        Keys.onReturnPressed: pressed()
        Keys.onSpacePressed: pressed()

        Icon {
            anchors.centerIn: parent
            name: transport.icon
            size: transport.large ? Icon.L : Icon.M
            color: transport.dim ? Theme.color.island.muted : Theme.color.island.primary
        }

        HoverHandler { id: hover }

        MouseArea {
            anchors.fill: parent
            onClicked: transport.pressed()
        }
    }

    Column {
        id: rows

        anchors.left: parent.left
        anchors.right: parent.right
        spacing: Theme.space.m
        visible: !section.nothing

        Item {
            anchors.left: parent.left
            anchors.right: parent.right
            height: art.height

            Rectangle {
                id: art

                anchors.left: parent.left
                width: Theme.component.island.buttonSize + Theme.space.l
                height: width
                radius: Theme.space.s
                color: Theme.color.island.raised
                clip: true

                Icon {
                    anchors.centerIn: parent
                    name: "music"
                    size: Icon.M
                    color: Theme.color.island.secondary
                    visible: cover.status !== Image.Ready
                }

                Image {
                    id: cover

                    objectName: "cover"
                    anchors.fill: parent
                    source: !section.nothing && typeof section.media.art === "string" ? section.media.art : ""
                    sourceSize.width: width
                    sourceSize.height: height
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                    visible: status === Image.Ready
                }
            }

            Column {
                anchors.left: art.right
                anchors.leftMargin: Theme.space.l + Theme.space.xxs
                anchors.right: bars.left
                anchors.rightMargin: Theme.space.l
                anchors.verticalCenter: parent.verticalCenter

                Text {
                    objectName: "title"
                    anchors.left: parent.left
                    anchors.right: parent.right
                    text: section.nothing ? "" : section.media.title
                    elide: Text.ElideRight
                    color: Theme.color.island.primary
                    font.family: Theme.type.family.sans
                    font.pixelSize: Theme.type.size.bodyL
                    font.weight: Math.max(1, Theme.type.weight.semibold)
                }

                Text {
                    objectName: "artist"
                    anchors.left: parent.left
                    anchors.right: parent.right
                    text: section.nothing ? "" : section.media.artist
                    visible: text !== ""
                    elide: Text.ElideRight
                    color: Theme.color.island.secondary
                    font.family: Theme.type.family.sans
                    font.pixelSize: Theme.type.size.bodyS
                }
            }

            MusicBars {
                id: bars

                objectName: "bars"
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                playing: !section.nothing && section.media.playing === true
            }
        }

        Item {
            objectName: "progress"
            anchors.left: parent.left
            anchors.right: parent.right
            height: at.implicitHeight
            visible: section.timed

            Text {
                id: at

                objectName: "position"
                anchors.left: parent.left
                text: section.timed ? section.clock(section.media.position) : ""
                color: Theme.color.island.secondary
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.bodyS
                font.features: ({ "tnum": 1 })
            }

            Rectangle {
                id: track

                objectName: "track"
                anchors.left: at.right
                anchors.leftMargin: Theme.space.l
                anchors.right: whole.left
                anchors.rightMargin: Theme.space.l
                anchors.verticalCenter: parent.verticalCenter
                height: Theme.space.s
                radius: height >> 1
                color: Theme.color.island.line

                Rectangle {
                    objectName: "fill"
                    anchors.left: parent.left
                    width: section.timed ? Math.round(parent.width * Math.max(0, Math.min(1, section.media.position / section.media.length))) : 0
                    height: parent.height
                    radius: parent.radius
                    color: Theme.color.island.primary
                }
            }

            Text {
                id: whole

                objectName: "length"
                anchors.right: parent.right
                text: section.timed ? section.clock(section.media.length) : ""
                color: Theme.color.island.secondary
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.bodyS
                font.features: ({ "tnum": 1 })
            }
        }

        Item {
            anchors.left: parent.left
            anchors.right: parent.right
            height: Theme.component.island.buttonSize

            Transport {
                objectName: "shuffle"
                anchors.left: parent.left
                visible: !section.nothing && section.media.canShuffle === true
                icon: "shuffle"
                on: !section.nothing && section.media.shuffle === true
                accessibleName: I18n.t("island-music-shuffle")
                Accessible.checkable: true
                Accessible.checked: on
                onPressed: section.media.setShuffle(!on)
            }

            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Theme.space.xl + Theme.space.xl
                // The order of time is the same in both directions of writing.
                LayoutMirroring.enabled: false

                Transport {
                    objectName: "previous"
                    enabled: !section.nothing && section.media.canPrevious === true
                    dim: !enabled
                    icon: "skip-back"
                    accessibleName: I18n.t("island-music-previous")
                    onPressed: section.media.previous()
                }

                Transport {
                    objectName: "toggle"
                    enabled: !section.nothing && section.media.canToggle === true
                    icon: !section.nothing && section.media.playing === true ? "pause" : "play"
                    large: true
                    accessibleName: !section.nothing && section.media.playing === true ? I18n.t("island-music-pause") : I18n.t("island-music-play")
                    onPressed: section.media.toggle()
                }

                Transport {
                    objectName: "next"
                    enabled: !section.nothing && section.media.canNext === true
                    dim: !enabled
                    icon: "skip-forward"
                    accessibleName: I18n.t("island-music-next")
                    onPressed: section.media.next()
                }
            }
        }
    }

    Text {
        id: empty

        objectName: "empty"
        anchors.left: parent.left
        anchors.right: parent.right
        visible: section.nothing
        text: I18n.t("island-music-empty")
        wrapMode: Text.WordWrap
        color: Theme.color.island.secondary
        font.family: Theme.type.family.sans
        font.pixelSize: Theme.type.size.body
    }
}
