//! Just enough of URL handling for the parsers: split, join, normalise and form-encode. Addresses are
//! `http(s)://host/path?query`; anything fancier is not something the sources send.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub scheme: String,
    pub netloc: String,
    pub path: String,
    pub query: String,
}

impl Address {
    /// `None` when there is no `scheme://`.
    pub fn parse(url: &str) -> Option<Self> {
        let (scheme, rest) = url.split_once("://")?;
        if scheme.is_empty()
            || !scheme
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || "+-.".contains(character))
        {
            return None;
        }
        let rest = rest.split('#').next().unwrap_or("");
        let (before_query, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (netloc, path) = match before_query.find('/') {
            Some(index) => before_query.split_at(index),
            None => (before_query, ""),
        };
        Some(Self {
            scheme: scheme.to_owned(),
            netloc: netloc.to_owned(),
            path: path.to_owned(),
            query: query.to_owned(),
        })
    }

    /// Lower case host without user info and port; empty when the address has none.
    pub fn host(&self) -> String {
        let after_user = self.netloc.rsplit('@').next().unwrap_or("");
        let host = if after_user.starts_with('[') {
            after_user
                .split(']')
                .next()
                .unwrap_or("")
                .trim_start_matches('[')
        } else {
            after_user.split(':').next().unwrap_or("")
        };
        host.to_lowercase()
    }

    fn render(&self) -> String {
        let query = if self.query.is_empty() {
            String::new()
        } else {
            format!("?{}", self.query)
        };
        format!("{}://{}{}{query}", self.scheme, self.netloc, self.path)
    }
}

/// Scheme and host in lower case, no fragment: the form an address is compared and stored in.
pub fn normalise(url: &str) -> String {
    match Address::parse(url) {
        Some(address) => Address {
            scheme: address.scheme.to_lowercase(),
            netloc: address.netloc.to_lowercase(),
            ..address
        }
        .render(),
        None => url.split('#').next().unwrap_or("").to_owned(),
    }
}

fn remove_dot_segments(path: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let segments: Vec<&str> = path.split('/').collect();
    let last = segments.len().saturating_sub(1);
    for (index, segment) in segments.iter().enumerate() {
        match *segment {
            "." => {
                if index == last {
                    kept.push("");
                }
            }
            ".." => {
                if kept.len() > 1 {
                    kept.pop();
                }
                if index == last {
                    kept.push("");
                }
            }
            other => kept.push(other),
        }
    }
    kept.join("/")
}

/// `reference` resolved against the page `base`, as a browser would follow a link.
pub fn join(base: &str, reference: &str) -> String {
    let reference = reference.trim();
    if Address::parse(reference).is_some() {
        return reference.to_owned();
    }
    let Some(base) = Address::parse(base) else {
        return reference.to_owned();
    };
    if let Some(network_path) = reference.strip_prefix("//") {
        return format!("{}://{network_path}", base.scheme);
    }
    let without_fragment = reference.split('#').next().unwrap_or("");
    let (path_part, query) = without_fragment
        .split_once('?')
        .unwrap_or((without_fragment, ""));
    let (path, query) = if path_part.is_empty() {
        let kept = if without_fragment.contains('?') {
            query.to_owned()
        } else {
            base.query.clone()
        };
        (base.path.clone(), kept)
    } else if path_part.starts_with('/') {
        (remove_dot_segments(path_part), query.to_owned())
    } else {
        let directory = base.path.rsplit_once('/').map_or("", |(head, _)| head);
        (
            remove_dot_segments(&format!("{directory}/{path_part}")),
            query.to_owned(),
        )
    };
    Address {
        path,
        query,
        ..base
    }
    .render()
}

/// `application/x-www-form-urlencoded` of one value: unreserved characters stay, a space is `+`.
pub fn form_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(char::from(byte));
            }
            b' ' => encoded.push('+'),
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

/// `key=value&…` in the given order.
pub fn form_query(pairs: &[(&str, String)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", form_encode(key), form_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_follows_links_like_a_browser() {
        let base = "https://example.invalid/fog/1234.html";
        assert_eq!(
            join(base, "/download/1/"),
            "https://example.invalid/download/1/"
        );
        assert_eq!(join(base, "a.jpg"), "https://example.invalid/fog/a.jpg");
        assert_eq!(join(base, "../x/"), "https://example.invalid/x/");
        assert_eq!(
            join(base, "//cdn.invalid/p.jpg"),
            "https://cdn.invalid/p.jpg"
        );
        assert_eq!(
            join(base, "https://other.invalid/z"),
            "https://other.invalid/z"
        );
        assert_eq!(
            join("https://example.invalid", "/a"),
            "https://example.invalid/a"
        );
    }

    #[test]
    fn normalise_lowercases_scheme_and_host_and_drops_fragment() {
        assert_eq!(
            normalise("HTTPS://Example.INVALID/Path?Q=1#frag"),
            "https://example.invalid/Path?Q=1"
        );
    }

    #[test]
    fn form_encode_matches_quote_plus() {
        assert_eq!(form_encode("a b&c/ü"), "a+b%26c%2F%C3%BC");
    }

    #[test]
    fn host_drops_user_and_port() {
        let address = Address::parse("http://User@Example.Invalid:8080/x").unwrap();
        assert_eq!(address.host(), "example.invalid");
    }
}
