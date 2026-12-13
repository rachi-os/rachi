//! Readable names: `<prefix>-<subject words>-<NNN>`, lowercase ASCII (`names.py`).

use rachi_agent::AgentError;

const MAX_WORDS: usize = 6;
const NUMBER_DIGITS: usize = 3;
const GENERATED_PREFIXES: [&str; 4] = ["wallhaven", "pexels", "pinterest", "zastavok"];
const STOP_WORDS: &str = "a an and the of in on at to for with from by or is are as it its this that these those \
    over under into wallpaper wallpapers background backgrounds image images photo photography picture hd uhd \
    4k 8k ultrawide simple pexels wallhaven pinterest pin free download desktop high resolution quality \
    i v na s so iz za k po ili the";

/// The Latin form of one lower-case Cyrillic letter (Russian and Ukrainian); other characters stay as they are.
fn latin_of(letter: char) -> Option<&'static str> {
    Some(match letter {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' | 'ґ' => "g",
        'д' => "d",
        'е' | 'ё' | 'э' => "e",
        'ж' => "zh",
        'з' => "z",
        'и' | 'і' => "i",
        'й' | 'ы' => "y",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ъ' | 'ь' => "",
        'ю' => "yu",
        'я' => "ya",
        'ї' => "yi",
        'є' => "ye",
        _ => return None,
    })
}

/// Lower-cases the text and writes its Cyrillic letters in Latin.
pub fn transliterate(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.to_lowercase().chars() {
        match latin_of(letter) {
            Some(latin) => out.push_str(latin),
            None => out.push(letter),
        }
    }
    out
}

fn latin_runs(text: &str) -> Vec<String> {
    transliterate(text)
        .split(|character: char| !character.is_ascii_lowercase())
        .filter(|run| !run.is_empty())
        .map(str::to_owned)
        .collect()
}

fn is_stop_word(word: &str) -> bool {
    STOP_WORDS.split_whitespace().any(|stop| stop == word)
}

/// The distinct Latin words of the text, in order, without stop words and one-letter words.
pub fn words_of(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for word in latin_runs(text) {
        if !is_stop_word(&word) && word.len() > 1 && !words.contains(&word) {
            words.push(word);
        }
    }
    words
}

/// A title like `Wallhaven abc123`: a source name and one word, which says nothing about the picture.
fn is_generated_title(title: &str) -> bool {
    let mut parts = title.split_whitespace();
    let (Some(first), Some(second), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    GENERATED_PREFIXES.contains(&first.to_lowercase().as_str())
        && second
            .chars()
            .all(|character| character.is_alphanumeric() || character == '_')
}

/// Words from the title; when it yields none (or is a generated title), from the tags; `image` when still none.
pub fn subject_words(title: Option<&str>, tags: &[&str], limit: usize) -> Vec<String> {
    let mut candidates = match title {
        Some(title) if !title.is_empty() && !is_generated_title(title) => words_of(title),
        _ => Vec::new(),
    };
    if candidates.is_empty() {
        for tag in tags {
            for word in words_of(tag) {
                if !candidates.contains(&word) {
                    candidates.push(word);
                }
            }
        }
    }
    candidates.truncate(limit);
    if candidates.is_empty() {
        candidates.push("image".to_owned());
    }
    candidates
}

/// `subject_words` with the default limit of six words.
pub fn default_subject_words(title: Option<&str>, tags: &[&str]) -> Vec<String> {
    subject_words(title, tags, MAX_WORDS)
}

/// The number of `<prefix>-<words>-<NNN>` when `name` has that shape.
fn number_in(name: &str, prefix: &str) -> Option<u64> {
    let rest = name.strip_prefix(prefix)?.strip_prefix('-')?;
    let (_, digits) = rest.rsplit_once('-')?;
    let all_digits = digits.bytes().all(|byte| byte.is_ascii_digit());
    if digits.len() < NUMBER_DIGITS || !all_digits {
        return None;
    }
    digits.parse().ok()
}

/// `<prefix>-<words>-<NNN>`; NNN runs on within the prefix, so every name stays unique.
pub fn build_name(prefix: &str, words: &[String], existing_names: &[String]) -> String {
    let prefix = latin_runs(prefix)
        .into_iter()
        .next()
        .unwrap_or_else(|| "image".to_owned());
    let highest = existing_names
        .iter()
        .filter_map(|name| number_in(name, &prefix))
        .max()
        .unwrap_or(0);
    let mut kept: Vec<&String> = words.iter().filter(|word| **word != prefix).collect();
    if kept.is_empty() {
        kept = words.iter().collect();
    }
    let subject: Vec<&str> = kept
        .iter()
        .take(MAX_WORDS)
        .map(|word| word.as_str())
        .collect();
    format!("{prefix}-{}-{:03}", subject.join("-"), highest + 1)
}

/// The name itself when it is lowercase ASCII letters and digits with single hyphens.
pub fn validate_name(name: &str) -> Result<&str, AgentError> {
    let valid = !name.is_empty()
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        });
    if valid {
        Ok(name)
    } else {
        Err(AgentError::invalid_input(
            "a name is lowercase ASCII letters, digits and single hyphens",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn subject_from_title_drops_stop_words_and_numbers() {
        let words = default_subject_words(
            Some("The Misty Mountains of 2024 over a Lake, 4K wallpaper"),
            &[],
        );
        assert_eq!(words, ["misty", "mountains", "lake"]);
    }

    #[test]
    fn cyrillic_is_transliterated() {
        assert_eq!(
            default_subject_words(Some("озеро, горы, ночной город"), &[]),
            ["ozero", "gory", "nochnoy", "gorod"]
        );
        assert_eq!(transliterate("Щука ёж"), "shchuka ezh");
        assert_eq!(transliterate("Ї є ґ ъь"), "yi ye g ");
    }

    #[test]
    fn zastavok_slugs_become_words() {
        assert_eq!(
            default_subject_words(Some("zastavok-noch-gorod-1920x1080"), &[]),
            ["zastavok", "noch", "gorod"]
        );
        assert_eq!(
            default_subject_words(Some("Тихое озеро — Утро в горах №5"), &[]),
            ["tikhoe", "ozero", "utro", "gorakh"]
        );
    }

    #[test]
    fn tags_are_the_fallback_when_the_title_is_generated_or_empty() {
        assert_eq!(
            default_subject_words(
                Some("Wallhaven abc123"),
                &["night city", "ultrawide", "rain"]
            ),
            ["night", "city", "rain"]
        );
        assert_eq!(
            default_subject_words(Some(""), &["Foggy forest"]),
            ["foggy", "forest"]
        );
        assert_eq!(default_subject_words(None, &[]), ["image"]);
    }

    #[test]
    fn at_most_six_words() {
        let words = default_subject_words(Some("one two three four five six seven eight"), &[]);
        assert_eq!(
            build_name("landscape", &words, &[]),
            "landscape-one-two-three-four-five-six-001"
        );
    }

    #[test]
    fn build_name_unique_suffix() {
        let existing = strings(&[
            "landscape-misty-lake-001",
            "landscape-fir-forest-007",
            "anime-rain-city-002",
            "landscape-x",
        ]);
        assert_eq!(
            build_name("landscape", &strings(&["new", "scene"]), &existing),
            "landscape-new-scene-008"
        );
        assert_eq!(
            build_name("anime", &strings(&["new"]), &existing),
            "anime-new-003"
        );
        assert_eq!(
            build_name("night", &strings(&["new"]), &existing),
            "night-new-001"
        );
        assert_eq!(build_name("пейзаж", &strings(&["x"]), &[]), "peyzazh-x-001");
    }

    #[test]
    fn validate_name_rejects_path() {
        assert_eq!(validate_name("abc-1").unwrap(), "abc-1");
        for bad in [
            "", "Abc", "a b", "a--b", "-a", "тест", "../etc", "a/b", "a-",
        ] {
            assert_eq!(
                validate_name(bad).unwrap_err().id(),
                "input.invalid",
                "{bad}"
            );
        }
    }
}
