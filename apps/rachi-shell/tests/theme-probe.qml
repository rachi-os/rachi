import QtQml
import Quickshell
import Rachi.Shell.Theme
import Rachi.Ui

// Run by tools/rachi/tests/shell_theme.rs under Quickshell (offscreen): the theme host with the command the test
// gives, and one PROBE line per theme loaded or refused, with what the `Theme` singleton holds at that moment.
ShellRoot {
    id: root

    // A colour as its channels, 0 to 255: what QML made of the text the theme holds.
    function channels(color) {
        return [Math.round(color.r * 255), Math.round(color.g * 255), Math.round(color.b * 255), Math.round(color.a * 255)].join(",")
    }

    function seen() {
        const shadow = Theme.effects.elevation ? Theme.effects.elevation["2"] : null
        return [Theme.ui.scheme, Theme.color.bg.base, Theme.component.barPanel.height.m,
            Theme.component.barPanel.textSize.m, Theme.effects.opacity.bar, shadow ? shadow.blur : "-", Theme.ui.effects,
            "selected=" + channels(Theme.color.state.selected),
            "shadow=" + (shadow ? channels(Qt.color(shadow.color)) : "-")].join(" ")
    }

    ThemeHost {
        command: JSON.parse(Quickshell.env("RACHI_THEME_COMMAND"))
        onAskedChanged: console.log("PROBE asked " + asked)
        onLoaded: generation => console.log("PROBE loaded " + generation + " " + root.seen())
        onRefused: message => console.log("PROBE refused " + root.seen() + " | " + message)
    }
}
