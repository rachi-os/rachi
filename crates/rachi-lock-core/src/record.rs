//! The text of the attempt record: what the bridge keeps in the user's runtime directory so that a
//! restart of the lock finds the count and the pause again.
//!
//! One JSON object, `{"version":1,"wrong":3,"paused_until_ms":123456}`; the end is milliseconds
//! since boot (`CLOCK_BOOTTIME`), absent when no pause runs. No password is ever in it.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::ladder::Ladder;

/// The only format there is; a file of another version counts as damaged.
pub const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u32,
    wrong: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paused_until_ms: Option<u64>,
}

/// The text to write for `ladder`.
pub fn render(ladder: &Ladder) -> String {
    let record = Record {
        version: VERSION,
        wrong: ladder.wrong(),
        paused_until_ms: ladder
            .paused_until()
            .map(|end| u64::try_from(end.as_millis()).unwrap_or(u64::MAX)),
    };
    let mut text = serde_json::to_string(&record).unwrap_or_default();
    text.push('\n');
    text
}

/// The state in `text` at boot-time `now`; `None` when the text is not a record of this version.
pub fn parse(text: &[u8], now: Duration) -> Option<Ladder> {
    let record: Record = serde_json::from_slice(text).ok()?;
    (record.version == VERSION).then(|| {
        Ladder::restore(
            record.wrong,
            record.paused_until_ms.map(Duration::from_millis),
            now,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Duration = Duration::from_secs(1000);

    fn paused_ladder() -> Ladder {
        let mut ladder = Ladder::new();
        for _ in 0..3 {
            ladder.count_wrong(NOW);
        }
        ladder
    }

    #[test]
    fn a_record_reads_back_as_it_was_written() {
        let ladder = paused_ladder();
        let text = render(&ladder);
        assert_eq!(
            text,
            "{\"version\":1,\"wrong\":3,\"paused_until_ms\":1300000}\n"
        );
        assert_eq!(parse(text.as_bytes(), NOW), Some(ladder));
        let clean = render(&Ladder::new());
        assert_eq!(clean, "{\"version\":1,\"wrong\":0}\n");
        assert_eq!(parse(clean.as_bytes(), NOW), Some(Ladder::new()));
    }

    #[test]
    fn damaged_text_is_not_a_record() {
        for text in [
            &b""[..],
            b"\0\0\0",
            b"{",
            b"[]",
            b"{\"version\":2,\"wrong\":1}",
            b"{\"version\":1}",
            b"{\"version\":1,\"wrong\":-1}",
            b"{\"version\":1,\"wrong\":\"3\"}",
            b"{\"version\":1,\"wrong\":1,\"extra\":true}",
        ] {
            assert_eq!(parse(text, NOW), None, "{}", String::from_utf8_lossy(text));
        }
    }
}
