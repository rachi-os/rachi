pragma Singleton
import QtQuick

// Interface only (05.2, 23.2): the host sets `language`, `catalog` and `plurals`, in the form `rachi i18n show`
// gives (crates/rachi-i18n). A text of the catalog is a string with `{ $name }` placeholders, or the variants of
// one selector: `{ by, rules, when, other }`. No rule of a language is here: the plural category of a number is
// read from the table of the language the text came from (`plurals[rules]`), which the Rust side builds.
// A missing id is shown as the id; an argument that was not given leaves its placeholder.
QtObject {
    property string language
    property var catalog: ({})
    property var plurals: ({})

    // The variant for `value`: the value itself, then its plural category, then the default.
    function variant(text, value) {
        if (value === undefined)
            return text.other
        const exact = text.when[String(value)]
        if (exact !== undefined)
            return exact
        const table = plurals[text.rules]
        if (!table || !Number.isInteger(value) || value < 0)
            return text.other
        // The table holds every number below its length; a larger one is read in its upper half, by its last digits.
        const half = table.length >> 1
        const chosen = text.when[table[value < table.length ? value : half + value % half]]
        return chosen === undefined ? text.other : chosen
    }

    function t(id, args) {
        const known = catalog[id]
        if (known === undefined)
            return id
        const text = typeof known === "string" ? known : variant(known, args ? args[known.by] : undefined)
        return text.replace(/\{ \$([\w-]+) \}/g, (match, name) => args && args[name] !== undefined ? args[name] : match)
    }
}
