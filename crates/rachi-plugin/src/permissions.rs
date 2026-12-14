//! The allowlist rows a `permissions` entry may expand to (05.3, ADR-0041).
//!
//! Data, not code: a right that matches no row is not allowed in a manifest. Only the rows the
//! privileged side gates in v1.0 are here (05.4 "Расширение списка"): `ipc` topics of
//! `rachi-ipc` and `polkit` actions. The other rights of the table of 05.4 (`filesystem`,
//! `network`, `dbus`, ...) belong to the profile of the sandbox after v1.0 and have no row yet.

/// What an item of a right has to look like to expand to an allowlist row.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub right: &'static str,
    /// The item must start with this.
    pub prefix: &'static str,
    /// The last segment of the item may be `*`.
    pub wildcard: bool,
}

pub const ALLOWLIST: [Row; 2] = [
    Row {
        right: "ipc",
        prefix: "",
        wildcard: true,
    },
    Row {
        right: "polkit",
        prefix: "org.rachi.",
        wildcard: false,
    },
];

/// Whether `item` of `right` expands to an allowlist row.
pub fn expands(right: &str, item: &str) -> bool {
    let Some(row) = ALLOWLIST.iter().find(|row| row.right == right) else {
        return false;
    };
    item.starts_with(row.prefix) && is_dotted(item, row.wildcard)
}

fn is_dotted(item: &str, wildcard: bool) -> bool {
    let mut segments = item.split('.').peekable();
    while let Some(segment) = segments.next() {
        let last = segments.peek().is_none();
        let plain = !segment.is_empty()
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        if !(plain || (wildcard && last && segment == "*")) {
            return false;
        }
    }
    true
}
