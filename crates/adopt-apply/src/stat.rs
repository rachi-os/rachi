//! Mode and owner of a path, which `Host` has no call for.

use rachi_host::{Host, HostError};
use serde::{Deserialize, Serialize};

use crate::error::Result;

/// Who owns a path and with which permission bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ownership {
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
}

/// Asks `stat` for the mode (octal), the user id and the group id of `path`.
pub fn ownership_of(host: &mut dyn Host, path: &str) -> Result<Ownership> {
    let argv = ["stat", "--format", "%a %u %g", path];
    let output = host.query(&argv)?.checked(&argv)?;
    parse(&output.stdout_text())
        .ok_or_else(|| HostError::new(argv.join(" "), "the answer is not `mode uid gid`").into())
}

fn parse(text: &str) -> Option<Ownership> {
    let mut fields = text.split_whitespace();
    let mode = u32::from_str_radix(fields.next()?, 8).ok()?;
    let uid = fields.next()?.parse().ok()?;
    let gid = fields.next()?.parse().ok()?;
    Some(Ownership { mode, uid, gid })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mode_is_read_as_octal() {
        assert_eq!(
            parse("644 1000 1001\n"),
            Some(Ownership {
                mode: 0o644,
                uid: 1000,
                gid: 1001
            })
        );
        assert_eq!(parse("rw 1 2"), None);
        assert_eq!(parse("644"), None);
    }
}
