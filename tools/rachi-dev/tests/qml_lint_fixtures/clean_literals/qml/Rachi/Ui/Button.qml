import QtQuick
import QtQuick.Layouts

Item {
    width: 44
    height: 24
    opacity: 0
    scale: 1
    anchors.left: parent.left
    anchors.right: parent.right
    anchors.leftMargin: Theme.space.m
    Accessible.name: I18n.t("button.save")
    property string text: I18n.t("button.save", { count: 1 })
    property string objectName: "save"
    LayoutMirroring.enabled: false
}
