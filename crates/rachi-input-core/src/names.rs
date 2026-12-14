/// A layout or variant name: lower case letters, digits, `_` and `-`, starting with a letter.
pub fn is_xkb_name(text: &str) -> bool {
    let mut bytes = text.bytes();
    text.len() <= 32
        && bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
        })
}

/// An xkb option: `group:name`, both parts of the same alphabet as a name.
pub fn is_xkb_option(text: &str) -> bool {
    text.split_once(':').is_some_and(|(group, name)| {
        is_xkb_name(group)
            && !name.is_empty()
            && name.len() <= 32
            && name.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
            })
    })
}
