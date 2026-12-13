//! The package lists as they were before, so that undo can compare.

use rachi_host::Host;

use crate::error::Result;

const EXPLICIT_HEADER: &str = "[explicit]";
const INSTALLED_HEADER: &str = "[installed]";

/// `name version` lines of the explicitly installed packages and of all
/// installed ones, as `pacman` prints them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackagesBefore {
    pub explicit: Vec<String>,
    pub installed: Vec<String>,
}

impl PackagesBefore {
    /// Reads both lists from the package manager.
    pub fn read(host: &mut dyn Host) -> Result<Self> {
        Ok(Self {
            explicit: listing(host, &["pacman", "--query", "--explicit"])?,
            installed: listing(host, &["pacman", "--query"])?,
        })
    }

    /// The text of `packages-before.txt`: two sections, each sorted.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for (header, lines) in [
            (EXPLICIT_HEADER, &self.explicit),
            (INSTALLED_HEADER, &self.installed),
        ] {
            text.push_str(header);
            text.push('\n');
            for line in lines {
                text.push_str(line);
                text.push('\n');
            }
        }
        text
    }

    /// The reverse of [`PackagesBefore::to_text`].
    pub fn from_text(text: &str) -> Self {
        let mut before = Self::default();
        let mut section = None;
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            match line {
                EXPLICIT_HEADER => section = Some(&mut before.explicit),
                INSTALLED_HEADER => section = Some(&mut before.installed),
                _ => {
                    if let Some(lines) = section.as_mut() {
                        lines.push(line.to_owned());
                    }
                }
            }
        }
        before
    }
}

fn listing(host: &mut dyn Host, argv: &[&str]) -> Result<Vec<String>> {
    let output = host.query(argv)?.checked(argv)?;
    let mut lines: Vec<String> = output
        .stdout_text()
        .lines()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect();
    lines.sort();
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_reads_back_as_written() {
        let before = PackagesBefore {
            explicit: vec!["base 3-1".to_owned()],
            installed: vec!["base 3-1".to_owned(), "glibc 2.42-1".to_owned()],
        };
        assert_eq!(PackagesBefore::from_text(&before.to_text()), before);
    }
}
