import QtQml.Models

// The pages of the gallery: one per component of `Rachi.Ui` (spec 24, "a component without a page is not
// finished"). `component` is the type name in `qml/Rachi/Ui/qmldir`; tst_gallery.qml holds the two lists
// against each other. A page has no content yet: what a page shows is designed with its component.
ListModel {
    ListElement { component: "Rtl" }
}
