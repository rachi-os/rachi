import QtQml
import Quickshell
import Rachi.Shell.Theme
import Rachi.Ui

// Run by tools/rachi/tests/shell_theme.rs under Quickshell (offscreen): the theme host with the command the test
// gives, and one PROBE line per theme loaded or refused, with what the `Theme` singleton holds at that moment.
ShellRoot {
    id: root

    function seen() {
        const shadow = Theme.effects.elevation ? Theme.effects.elevation["2"].blur : "-"
        return [Theme.ui.scheme, Theme.color.bg.base, Theme.component.barPanel.height.m,
            Theme.component.barPanel.textSize.m, Theme.effects.opacity.bar, shadow, Theme.ui.effects].join(" ")
    }

    ThemeHost {
        command: JSON.parse(Quickshell.env("RACHI_THEME_COMMAND"))
        pollMs: 300
        onLoaded: generation => console.log("PROBE loaded " + generation + " " + root.seen())
        onRefused: message => console.log("PROBE refused " + root.seen() + " | " + message)
    }
}
