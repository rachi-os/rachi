import QtQuick

// Root of an application window or a surface (23.3): mirrors the layout of everything under it when the
// language is written right to left. The host sets `language` (the same tag as I18n.language).
// `mirrored` follows the language; a host that needs to force a direction (a test, the gallery) assigns it.
// Rule: the primary subtag of the tag is one of the RTL scripts below; pseudo-locale ar-XB is `ar`.
Item {
    id: root

    property string language
    readonly property bool rightToLeft: /^(ar|ckb|dv|fa|he|ps|sd|ug|ur|yi)(-|$)/i.test(language)
    property bool mirrored: rightToLeft

    LayoutMirroring.enabled: mirrored
    LayoutMirroring.childrenInherit: true
}
