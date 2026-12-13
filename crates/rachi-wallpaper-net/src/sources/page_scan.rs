//! A small HTML scanner (the port of `_PageScan`): `<meta>`, `<link rel>`, `<a href>` with its text and
//! `<title>`. It does not build a tree and is forgiving, as pages are not always well formed.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub href: String,
    pub text: String,
    pub attributes: HashMap<String, String>,
}

#[derive(Debug, Default)]
pub struct PageScan {
    /// `property` or `name` (lower case) to `content`; the first one wins.
    pub meta: HashMap<String, String>,
    /// `rel` (lower case) to `href`; the first one wins.
    pub links: HashMap<String, String>,
    pub anchors: Vec<Anchor>,
    pub title: String,
}

struct Tag {
    name: String,
    closing: bool,
    attributes: HashMap<String, String>,
}

pub fn unescape_entities(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        result.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let decoded = after
            .find(';')
            .filter(|end| *end <= 10)
            .and_then(|end| entity(&after[..end]).map(|found| (found, end)));
        match decoded {
            Some((found, end)) => {
                result.push(found);
                rest = &after[end + 1..];
            }
            None => {
                result.push('&');
                rest = after;
            }
        }
    }
    result.push_str(rest);
    result
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ => {
            let digits = name.strip_prefix('#')?;
            let code = match digits.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => digits.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

fn skip_spaces(characters: &[char], mut index: usize) -> usize {
    while characters
        .get(index)
        .is_some_and(|character| character.is_whitespace())
    {
        index += 1;
    }
    index
}

fn read_attributes(characters: &[char], mut index: usize) -> (HashMap<String, String>, usize) {
    let mut attributes = HashMap::new();
    loop {
        index = skip_spaces(characters, index);
        match characters.get(index) {
            None => return (attributes, index),
            Some('>') => return (attributes, index + 1),
            Some('/') => index += 1,
            Some(_) => {
                let start = index;
                while characters.get(index).is_some_and(|character| {
                    !character.is_whitespace() && !"=>/".contains(*character)
                }) {
                    index += 1;
                }
                if index == start {
                    index += 1;
                    continue;
                }
                let name: String = characters[start..index]
                    .iter()
                    .collect::<String>()
                    .to_lowercase();
                index = skip_spaces(characters, index);
                if characters.get(index) != Some(&'=') {
                    continue;
                }
                index = skip_spaces(characters, index + 1);
                let (value, next) = read_value(characters, index);
                index = next;
                attributes.insert(name, unescape_entities(&value));
            }
        }
    }
}

fn read_value(characters: &[char], mut index: usize) -> (String, usize) {
    match characters.get(index) {
        Some(&quote) if quote == '"' || quote == '\'' => {
            let start = index + 1;
            index = start;
            while characters
                .get(index)
                .is_some_and(|character| *character != quote)
            {
                index += 1;
            }
            (characters[start..index].iter().collect(), index + 1)
        }
        _ => {
            let start = index;
            while characters
                .get(index)
                .is_some_and(|character| !character.is_whitespace() && *character != '>')
            {
                index += 1;
            }
            (characters[start..index].iter().collect(), index)
        }
    }
}

fn read_tag(characters: &[char], start: usize) -> Option<(Tag, usize)> {
    let mut index = start + 1;
    let closing = characters.get(index) == Some(&'/');
    if closing {
        index += 1;
    }
    let name_start = index;
    while characters
        .get(index)
        .is_some_and(|character| character.is_ascii_alphanumeric())
    {
        index += 1;
    }
    if index == name_start {
        return None;
    }
    let name: String = characters[name_start..index]
        .iter()
        .collect::<String>()
        .to_lowercase();
    let (attributes, end) = read_attributes(characters, index);
    Some((
        Tag {
            name,
            closing,
            attributes,
        },
        end,
    ))
}

fn find_from(characters: &[char], from: usize, pattern: &str) -> Option<usize> {
    let wanted: Vec<char> = pattern.chars().collect();
    (from..characters.len().saturating_sub(wanted.len() - 1))
        .find(|index| characters[*index..*index + wanted.len()] == wanted[..])
}

fn closing_script_end(characters: &[char], from: usize, name: &str) -> usize {
    let lower: Vec<char> = characters[from..]
        .iter()
        .flat_map(|character| character.to_lowercase())
        .collect();
    let needle: Vec<char> = format!("</{name}").chars().collect();
    let found = (0..lower.len().saturating_sub(needle.len() - 1))
        .find(|index| lower[*index..*index + needle.len()] == needle[..]);
    found.map_or(characters.len(), |offset| from + offset)
}

impl PageScan {
    pub fn parse(html: &str) -> Self {
        let characters: Vec<char> = html.chars().collect();
        let mut scan = Self::default();
        let mut open_anchor: Option<Anchor> = None;
        let mut in_title = false;
        let mut text = String::new();
        let mut index = 0;
        while index < characters.len() {
            if characters[index] != '<' {
                text.push(characters[index]);
                index += 1;
                continue;
            }
            if characters[index..].starts_with(&['<', '!', '-', '-']) {
                let end =
                    find_from(&characters, index + 4, "-->").map_or(characters.len(), |at| at + 3);
                index = end;
                continue;
            }
            let Some((tag, end)) = read_tag(&characters, index) else {
                text.push('<');
                index += 1;
                continue;
            };
            scan.flush_text(&mut text, open_anchor.as_mut(), in_title);
            index = end;
            if matches!(tag.name.as_str(), "script" | "style") && !tag.closing {
                index = closing_script_end(&characters, index, &tag.name);
                continue;
            }
            scan.handle_tag(tag, &mut open_anchor, &mut in_title);
        }
        scan.flush_text(&mut text, open_anchor.as_mut(), in_title);
        scan
    }

    fn flush_text(&mut self, text: &mut String, anchor: Option<&mut Anchor>, in_title: bool) {
        if text.is_empty() {
            return;
        }
        let decoded = unescape_entities(text);
        if let Some(anchor) = anchor {
            anchor.text.push_str(&decoded);
        }
        if in_title {
            self.title.push_str(&decoded);
        }
        text.clear();
    }

    fn handle_tag(&mut self, tag: Tag, open_anchor: &mut Option<Anchor>, in_title: &mut bool) {
        if tag.closing {
            match tag.name.as_str() {
                "a" => self.anchors.extend(open_anchor.take()),
                "title" => *in_title = false,
                _ => {}
            }
            return;
        }
        match tag.name.as_str() {
            "meta" => {
                let key = tag
                    .attributes
                    .get("property")
                    .or_else(|| tag.attributes.get("name"));
                if let (Some(key), Some(content)) = (
                    key.filter(|key| !key.is_empty()),
                    tag.attributes.get("content"),
                ) {
                    self.meta
                        .entry(key.to_lowercase())
                        .or_insert_with(|| content.clone());
                }
            }
            "link" => {
                if let (Some(relation), Some(href)) = (
                    tag.attributes.get("rel").filter(|rel| !rel.is_empty()),
                    tag.attributes.get("href"),
                ) {
                    self.links
                        .entry(relation.to_lowercase())
                        .or_insert_with(|| href.clone());
                }
            }
            "a" => {
                if let Some(href) = tag.attributes.get("href").filter(|href| !href.is_empty()) {
                    *open_anchor = Some(Anchor {
                        href: href.clone(),
                        text: String::new(),
                        attributes: tag.attributes.clone(),
                    });
                }
            }
            "title" => *in_title = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_reads_meta_links_anchors_and_title() {
        let scan = PageScan::parse(
            "<title>T &amp; U</title><meta property=\"OG:Title\" content='x'><meta name=\"og:title\" content=\"later\">\
             <link rel=image_src href=/a.jpg><!-- <a href=/no> --><a href=\"/p?a=1&amp;b=2\" class=\"next\">go <b>on</b></a>\
             <script>var a = \"<a href='/script'>\";</script>",
        );
        assert_eq!(scan.title, "T & U");
        assert_eq!(scan.meta.get("og:title").map(String::as_str), Some("x"));
        assert_eq!(
            scan.links.get("image_src").map(String::as_str),
            Some("/a.jpg")
        );
        assert_eq!(scan.anchors.len(), 1);
        assert_eq!(scan.anchors[0].href, "/p?a=1&b=2");
        assert_eq!(scan.anchors[0].text, "go on");
        assert_eq!(
            scan.anchors[0].attributes.get("class").map(String::as_str),
            Some("next")
        );
    }

    #[test]
    fn unescape_leaves_unknown_entities() {
        assert_eq!(
            unescape_entities("a &#65; &#x42; &nope; &"),
            "a A B &nope; &"
        );
    }
}
