import QtQuick
import QtTest
import Rachi.Ui

// `I18n.t` on the catalog form `rachi i18n show|build` gives (crates/rachi-i18n): plain texts, one selector
// per message, the plural tables of the languages. The same cases are in crates/rachi-i18n/tests/catalogs.rs
// for `Catalog::format`, the Rust side of the same rule.
TestCase {
    id: runner
    name: "i18n"

    property string shown: I18n.t("pages", { count: 2 })

    function table(one, few) {
        const categories = []
        for (let number = 0; number < 200; number++) {
            const lastTwo = number % 100
            const last = number % 10
            if (one(number, last, lastTwo))
                categories.push("one")
            else if (few(last, lastTwo))
                categories.push("few")
            else
                categories.push(few === never ? "other" : "many")
        }
        return categories
    }

    function never() {
        return false
    }

    readonly property var russian: ({
        greeting: "Привет, { $name }!",
        pages: {
            by: "count", rules: "ru", other: "{ $count } страниц",
            when: { one: "{ $count } страница", few: "{ $count } страницы", many: "{ $count } страниц", "0": "нет страниц" }
        },
        borrowed: { by: "count", rules: "en", other: "{ $count } pages", when: { one: "{ $count } page", other: "{ $count } pages" } },
        mood: { by: "kind", rules: "ru", other: "как-то", when: { good: "хорошо", other: "как-то" } }
    })

    function init() {
        I18n.plurals = {
            ru: table((number, last, lastTwo) => last === 1 && lastTwo !== 11, (last, lastTwo) => last >= 2 && last <= 4 && (lastTwo < 12 || lastTwo > 14)),
            en: table(number => number === 1, never)
        }
        I18n.catalog = russian
        I18n.language = "ru"
    }

    function cleanup() {
        I18n.plurals = {}
        I18n.catalog = {}
        I18n.language = ""
    }

    function test_plain_text_takes_arguments() {
        compare(I18n.t("greeting", { name: "Ann" }), "Привет, Ann!")
    }

    function test_missing_id_is_the_id_and_never_throws() {
        compare(I18n.t("no-such-id"), "no-such-id")
        compare(I18n.t("no-such-id", { count: 1 }), "no-such-id")
    }

    function test_missing_argument_stays_visible() {
        compare(I18n.t("greeting"), "Привет, { $name }!")
        compare(I18n.t("greeting", {}), "Привет, { $name }!")
        compare(I18n.t("pages"), "{ $count } страниц")
    }

    function test_plural_forms_follow_the_language_data() {
        return [
            { count: 1, text: "1 страница" }, { count: 2, text: "2 страницы" }, { count: 5, text: "5 страниц" },
            { count: 11, text: "11 страниц" }, { count: 21, text: "21 страница" }, { count: 104, text: "104 страницы" },
            { count: 111, text: "111 страниц" }, { count: 1000, text: "1000 страниц" }, { count: 1001, text: "1001 страница" },
            { count: 0, text: "нет страниц" }, { count: 1.5, text: "1.5 страниц" }, { count: -1, text: "-1 страниц" }
        ]
    }

    function test_plural_forms_follow_the_language(data) {
        compare(I18n.t("pages", { count: data.count }), data.text)
    }

    function test_a_text_of_the_fallback_language_keeps_its_own_rules() {
        compare(I18n.t("borrowed", { count: 21 }), "21 pages")
        compare(I18n.t("borrowed", { count: 1 }), "1 page")
    }

    function test_a_selector_over_a_word() {
        compare(I18n.t("mood", { kind: "good" }), "хорошо")
        compare(I18n.t("mood", { kind: "odd" }), "как-то")
    }

    function test_a_selector_without_its_plural_table_gives_the_default() {
        I18n.plurals = {}
        compare(I18n.t("pages", { count: 2 }), "2 страниц")
    }

    function test_a_new_catalog_refills_what_is_bound() {
        compare(runner.shown, "2 страницы")
        I18n.catalog = { pages: "{ $count } pages" }
        compare(runner.shown, "2 pages")
    }
}
