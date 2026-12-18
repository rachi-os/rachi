import QtQml
import Quickshell
import Rachi.Shell.I18n
import Rachi.Ui

// Run by tools/rachi/tests/shell_i18n.rs under Quickshell (offscreen): the i18n host with the command the test
// gives. `said` is bound to `I18n.t` as a component would bind it; one PROBE line whenever it changes and one per
// catalog loaded or refused.
ShellRoot {
    id: root

    readonly property string said: [I18n.language, I18n.t("greeting", { name: "Ann" }), I18n.t("windows", { count: 3, output: "DP-1" }),
        I18n.t("windows", { count: 21, output: "DP-1" }), I18n.t("only-english"), I18n.t("no-such-id")].join(" | ")

    onSaidChanged: console.log("PROBE said " + root.said)

    I18nHost {
        command: JSON.parse(Quickshell.env("RACHI_I18N_COMMAND"))
        onAskedChanged: console.log("PROBE asked " + asked)
        onLoaded: generation => console.log("PROBE loaded " + generation + " " + problems.length + " " + root.said)
        onRefused: message => console.log("PROBE refused " + root.said + " | " + message)
    }
}
