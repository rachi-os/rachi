//! The last good snapshot, read off the disk: in the initramfs there is no
//! snapshot service to ask, only the files it leaves beside each snapshot.

use std::path::{Path, PathBuf};

use rachi_host::{Host, Result};

/// The mark of a snapshot of a system that has started and was found sound.
pub const GOOD_MARK: &str = "rachi-good";

const SNAPSHOTS: &str = "@snapshots";
const CONTENT: &str = "snapshot";
const DESCRIPTION: &str = "info.xml";
const MODULES: &str = "usr/lib/modules";

/// The subvolume of a snapshot, from the top level of the file system.
pub fn subvolume_of(number: u32) -> String {
    format!("{SNAPSHOTS}/{number}/{CONTENT}")
}

/// The number in what [`subvolume_of`] gives.
pub fn number_in(subvolume: &str) -> Option<u32> {
    let (number, content) = subvolume
        .trim_start_matches('/')
        .strip_prefix(SNAPSHOTS)?
        .strip_prefix('/')?
        .split_once('/')?;
    (content == CONTENT).then(|| number.parse().ok())?
}

fn is_marked(description: &str) -> bool {
    description
        .split_once(&format!("<key>{GOOD_MARK}</key>"))
        .is_some_and(|(_, rest)| rest.trim_start().starts_with("<value>true</value>"))
}

/// The newest good snapshot the running kernel has its modules in. A
/// snapshot without them would start a system with no drivers.
pub fn newest_good<H: Host>(
    host: &mut H,
    top_level: &Path,
    kernel_release: &str,
) -> Result<Option<u32>> {
    let directory = top_level.join(SNAPSHOTS);
    let mut numbers: Vec<u32> = host
        .list(&directory)?
        .unwrap_or_default()
        .iter()
        .filter_map(|name| name.parse().ok())
        .collect();
    numbers.sort_unstable_by(|first, second| second.cmp(first));
    for number in numbers {
        let description: PathBuf = directory.join(number.to_string()).join(DESCRIPTION);
        let Some(content) = host.read(&description)? else {
            continue;
        };
        let modules = top_level
            .join(subvolume_of(number))
            .join(MODULES)
            .join(kernel_release);
        if is_marked(&String::from_utf8_lossy(&content)) && host.exists(&modules)? {
            return Ok(Some(number));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use rachi_host::FakeHost;

    use super::*;

    const RELEASE: &str = "7.3.6-arch1-1";

    fn with_snapshot(host: FakeHost, number: u32, mark: &str, release: &str) -> FakeHost {
        let description = format!(
            "<snapshot>\n  <num>{number}</num>\n  <userdata>\n    <key>{mark}</key>\n    \
             <value>true</value>\n  </userdata>\n</snapshot>\n"
        );
        host.with_file(format!("/top/@snapshots/{number}/info.xml"), description)
            .with_dir(format!(
                "/top/@snapshots/{number}/snapshot/usr/lib/modules/{release}"
            ))
    }

    fn newest(host: &FakeHost) -> Option<u32> {
        newest_good(&mut host.clone(), Path::new("/top"), RELEASE).unwrap()
    }

    #[test]
    fn the_newest_marked_one_is_taken_by_number_not_by_name() {
        let host = with_snapshot(FakeHost::new(), 9, GOOD_MARK, RELEASE);
        let host = with_snapshot(host, 10, GOOD_MARK, RELEASE);
        let host = with_snapshot(host, 11, "rachi-tx", RELEASE);
        assert_eq!(newest(&host), Some(10));
    }

    #[test]
    fn one_without_the_modules_of_the_kernel_is_passed_over() {
        let host = with_snapshot(FakeHost::new(), 3, GOOD_MARK, RELEASE);
        let host = with_snapshot(host, 4, GOOD_MARK, "7.4.0-arch1-1");
        assert_eq!(newest(&host), Some(3));
    }

    #[test]
    fn without_snapshots_there_is_none() {
        assert_eq!(newest(&FakeHost::new()), None);
        let host = FakeHost::new().with_dir("/top/@snapshots/1");
        assert_eq!(newest(&host), None);
    }

    #[test]
    fn a_mark_that_says_no_is_no_mark() {
        assert!(!is_marked("<key>rachi-good</key>\n<value>false</value>"));
        assert!(!is_marked(""));
    }

    #[test]
    fn the_number_is_read_back_from_the_subvolume() {
        assert_eq!(number_in(&subvolume_of(12)), Some(12));
        assert_eq!(number_in("/@snapshots/12/snapshot"), Some(12));
        for other in [
            "@",
            "@snapshots",
            "@snapshots/x/snapshot",
            "@snapshots/1/other",
        ] {
            assert_eq!(number_in(other), None, "{other}");
        }
    }
}
