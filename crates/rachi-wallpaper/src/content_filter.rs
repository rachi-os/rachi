//! The content filter of `fetch` and `pull` (`contentfilter.py`): what a source's tags and name say about an
//! image before it is downloaded. The word lists are the `[filter]` of `wall.toml` ([`Filter`]).

use crate::wall_config::Filter;

/// A tag that matched a substring word of `exclude_tags`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagHit {
    pub tag: String,
    pub word: String,
}

pub struct ContentFilter {
    words: Filter,
}

impl ContentFilter {
    pub fn new(words: Filter) -> Self {
        Self { words }
    }

    /// The first tag that contains one of `exclude_tags` (case-insensitive substring); an empty list excludes
    /// nothing.
    pub fn excluded_tag(&self, tags: &[String]) -> Option<TagHit> {
        tags.iter().find_map(|tag| {
            let lowered = tag.to_lowercase();
            self.words
                .exclude_tags
                .iter()
                .find(|word| !word.is_empty() && lowered.contains(word.as_str()))
                .map(|word| TagHit {
                    tag: tag.clone(),
                    word: word.clone(),
                })
        })
    }

    /// The first tag equal to one of `exclude_exact_tags`, ignoring case and surrounding blanks.
    pub fn excluded_exact_tag(&self, tags: &[String]) -> Option<String> {
        tags.iter()
            .find(|tag| {
                let lowered = tag.to_lowercase();
                self.words
                    .exclude_exact_tags
                    .iter()
                    .any(|word| word == lowered.trim())
            })
            .cloned()
    }

    /// The first of `exclude_name_words` found as a whole word of a title or a page address.
    pub fn excluded_name_word(&self, text: &str) -> Option<String> {
        let lowered = text.to_lowercase();
        let found: Vec<&str> = lowered
            .split(|symbol: char| !(symbol.is_ascii_digit() || is_letter(symbol)))
            .collect();
        self.words
            .exclude_name_words
            .iter()
            .find(|word| found.contains(&word.as_str()))
            .cloned()
    }
}

/// `a-z` and the Cyrillic letters the Python pattern `[0-9a-zа-яё]` names.
fn is_letter(symbol: char) -> bool {
    symbol.is_ascii_lowercase() || ('а'..='я').contains(&symbol) || symbol == 'ё'
}

/// Portrait images are never wanted: desktop wallpapers are wider than they are tall.
pub fn is_vertical(width: u32, height: u32) -> bool {
    height > width
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    fn defaults() -> ContentFilter {
        ContentFilter::new(Filter::default())
    }

    #[test]
    fn filter_substring_graves_matches_engraves() {
        let hit = defaults()
            .excluded_tag(&tags(&["Nature", "Engraves"]))
            .unwrap();
        assert_eq!(
            (hit.tag.as_str(), hit.word.as_str()),
            ("Engraves", "graves")
        );
        assert_eq!(defaults().excluded_tag(&tags(&["nature", "sea"])), None);
    }

    #[test]
    fn filter_empty_lists_are_no_filter() {
        let off = ContentFilter::new(Filter {
            exclude_tags: Vec::new(),
            exclude_exact_tags: Vec::new(),
            exclude_name_words: Vec::new(),
        });
        assert_eq!(off.excluded_tag(&tags(&["skull"])), None);
        assert_eq!(off.excluded_exact_tag(&tags(&["logo"])), None);
        assert_eq!(off.excluded_name_word("plyazh"), None);
    }

    #[test]
    fn filter_exact_tag_not_substring() {
        let filter = defaults();
        assert_eq!(
            filter.excluded_exact_tag(&tags(&["nature", "Logo"])),
            Some("Logo".to_owned())
        );
        assert_eq!(
            filter.excluded_exact_tag(&tags(&["texture", "context menu"])),
            None
        );
        assert_eq!(
            filter.excluded_exact_tag(&tags(&["  Text "])),
            Some("  Text ".to_owned())
        );
    }

    #[test]
    fn filter_vertical_skipped() {
        assert!(is_vertical(1080, 1920));
        assert!(!is_vertical(1920, 1080));
        assert!(!is_vertical(1000, 1000));
    }

    #[test]
    fn filter_name_words_zastavok() {
        let filter = defaults();
        assert_eq!(
            filter.excluded_name_word("more-plyazh-leto-040"),
            Some("plyazh".to_owned())
        );
        assert_eq!(filter.excluded_name_word("gory-peskovik-tuman"), None);
        assert_eq!(filter.excluded_name_word(""), None);
        assert_eq!(
            filter.excluded_name_word("Закат Cherep"),
            Some("cherep".to_owned())
        );
    }
}
