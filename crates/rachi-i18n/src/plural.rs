//! The plural categories of a language (CLDR, through `intl_pluralrules`) as a table a QML host can index: the
//! host has no plural rules of its own. Entry `n` is the category of the whole number `n` below 100; above,
//! the number is folded to `100 + n % 100`, which keeps everything the rules of most languages look at (the
//! number itself when small, its last digit, its last two digits). [`plural_table_fits`] says whether that is
//! true for a language.

use intl_pluralrules::{PluralCategory, PluralRuleType, PluralRules};
use unic_langid::LanguageIdentifier;

/// The number of entries of a table.
pub const TABLE_LENGTH: u64 = 200;

fn name(category: PluralCategory) -> &'static str {
    match category {
        PluralCategory::ZERO => "zero",
        PluralCategory::ONE => "one",
        PluralCategory::TWO => "two",
        PluralCategory::FEW => "few",
        PluralCategory::MANY => "many",
        PluralCategory::OTHER => "other",
    }
}

fn rules(language: &str) -> Option<PluralRules> {
    let tag: LanguageIdentifier = language.parse().ok()?;
    let primary: LanguageIdentifier = tag.language.as_str().parse().ok()?;
    PluralRules::create(primary, PluralRuleType::CARDINAL).ok()
}

/// Where the category of `number` is in the table.
pub fn plural_index(number: u64) -> usize {
    let folded = if number < TABLE_LENGTH {
        number
    } else {
        TABLE_LENGTH / 2 + number % (TABLE_LENGTH / 2)
    };
    usize::try_from(folded).unwrap_or(0)
}

/// The table of `language`; `None` when CLDR has no cardinal rules for it.
pub fn plural_table(language: &str) -> Option<Vec<&'static str>> {
    let rules = rules(language)?;
    (0..TABLE_LENGTH)
        .map(|number| rules.select(number).ok().map(name))
        .collect()
}

/// Whether the table gives the category CLDR gives, tried on every number to 20 000 and around a million
/// (where newer CLDR data changes the rules of some languages once more). A language without rules does not fit.
pub fn plural_table_fits(language: &str) -> bool {
    let (Some(rules), Some(table)) = (rules(language), plural_table(language)) else {
        return false;
    };
    (0..20_000_u64)
        .chain(1_000_000..1_000_200)
        .all(|number| rules.select(number).ok().map(name) == Some(table[plural_index(number)]))
}

#[cfg(test)]
mod tests {
    use super::{plural_index, plural_table, plural_table_fits};

    fn category(language: &str, number: u64) -> &'static str {
        plural_table(language).unwrap()[plural_index(number)]
    }

    #[test]
    fn russian_has_one_few_many() {
        let seen: Vec<_> = [1, 2, 5, 11, 21, 22, 25, 101, 111, 112, 1001, 1012]
            .into_iter()
            .map(|number| category("ru", number))
            .collect();
        assert_eq!(
            seen,
            [
                "one", "few", "many", "many", "one", "few", "many", "one", "many", "many", "one",
                "many"
            ]
        );
    }

    #[test]
    fn english_one_is_only_the_number_one() {
        assert_eq!(category("en", 1), "one");
        assert_eq!(category("en", 0), "other");
        assert_eq!(category("en", 101), "other");
        assert_eq!(category("en-GB", 1), "one");
    }

    #[test]
    fn the_table_fits_the_full_languages_and_says_when_it_does_not() {
        assert!(plural_table_fits("en"));
        assert!(plural_table_fits("ru"));
        assert!(plural_table_fits("ar"));
        assert!(plural_table_fits("fr"));
        // A language CLDR has no rules for has no table.
        assert!(!plural_table_fits("tlh"));
        assert!(plural_table("not a tag").is_none());
    }
}
