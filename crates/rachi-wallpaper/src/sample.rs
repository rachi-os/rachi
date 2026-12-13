//! `verify --sample N --seed S`: N entries are fetched again from their original source and hashed.
//! The download sits behind [`SourceHasher`]; the choice of entries is seeded and reproducible.
//!
//! The choice does not match Python's `random.Random(seed).sample` for the same seed (that needs a
//! Mersenne Twister and CPython's bit-exact `_randbelow`); a seed here repeats a run of this tool only.

use std::time::{SystemTime, UNIX_EPOCH};

use rachi_agent::AgentError;
use schemars::JsonSchema;
use serde::Serialize;

use crate::licences::label;
use crate::sources::Image;

/// Resolves an entry's source page and returns the sha256 of the image behind it.
pub trait SourceHasher {
    fn sha256_of_source(&self, source: &str) -> Result<String, AgentError>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SampleMismatch {
    pub id: String,
    pub source: String,
    pub expected: String,
    pub actual: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SampleFailure {
    pub id: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SampleReport {
    pub requested: usize,
    pub checked: usize,
    pub matched: usize,
    pub mismatched: Vec<SampleMismatch>,
    pub failed: Vec<SampleFailure>,
}

/// SplitMix64: small, seedable, and good enough to shuffle a sample.
struct Generator(u64);

impl Generator {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % bound as u64).unwrap_or(0)
    }
}

fn clock_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64)
}

/// `count` distinct positions out of `len`, the same for the same seed; no seed means a fresh choice.
pub fn pick_positions(len: usize, count: usize, seed: Option<u64>) -> Vec<usize> {
    let mut generator = Generator(seed.unwrap_or_else(clock_seed));
    let mut positions: Vec<usize> = (0..len).collect();
    let take = count.min(len);
    for index in 0..take {
        let other = index + generator.below(len - index);
        positions.swap(index, other);
    }
    positions.truncate(take);
    positions
}

/// Hashes `count` entries (with a sha256, not withdrawn) again from their source. An entry without a source
/// or a source that cannot be read is `failed`, a different hash is `mismatched`.
pub fn check_sample(
    images: &[Image],
    count: usize,
    seed: Option<u64>,
    hasher: &impl SourceHasher,
) -> SampleReport {
    let candidates: Vec<&Image> = images
        .iter()
        .filter(|image| image.withdrawn.is_none())
        .filter(|image| image.sha256.as_deref().is_some_and(|sha| !sha.is_empty()))
        .collect();
    let chosen = pick_positions(candidates.len(), count, seed);
    let mut report = SampleReport {
        requested: count,
        checked: chosen.len(),
        matched: 0,
        mismatched: Vec::new(),
        failed: Vec::new(),
    };
    for position in chosen {
        let image = candidates[position];
        let id = label(image);
        let expected = image.sha256.clone().unwrap_or_default();
        let source = image.source.clone().unwrap_or_default();
        if source.is_empty() {
            report.failed.push(SampleFailure {
                id,
                error: "entry has no source".into(),
            });
            continue;
        }
        match hasher.sha256_of_source(&source) {
            Err(error) => report.failed.push(SampleFailure {
                id,
                error: error.to_string(),
            }),
            Ok(actual) if actual == expected => report.matched += 1,
            Ok(actual) => report.mismatched.push(SampleMismatch {
                id,
                source,
                expected,
                actual,
            }),
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::error::net_unavailable;

    struct Table(BTreeMap<String, Result<String, String>>);

    impl SourceHasher for Table {
        fn sha256_of_source(&self, source: &str) -> Result<String, AgentError> {
            match self.0.get(source) {
                Some(Ok(sha)) => Ok(sha.clone()),
                Some(Err(reason)) => Err(net_unavailable(source, reason)),
                None => Err(net_unavailable(source, "unknown")),
            }
        }
    }

    fn entry(number: usize) -> Image {
        Image {
            id: Some(format!("x-{number}")),
            source: Some(format!("https://example.org/{number}")),
            sha256: Some(format!("{number:064x}")),
            ..Image::default()
        }
    }

    fn table(pairs: &[(usize, Result<String, String>)]) -> Table {
        Table(
            pairs
                .iter()
                .map(|(number, result)| (format!("https://example.org/{number}"), result.clone()))
                .collect(),
        )
    }

    #[test]
    fn sample_matching_entries_pass() {
        let hasher = table(&[
            (1, Ok(format!("{:064x}", 1))),
            (2, Ok(format!("{:064x}", 2))),
        ]);
        let report = check_sample(&[entry(1), entry(2)], 5, Some(1), &hasher);
        assert_eq!(
            (report.requested, report.checked, report.matched),
            (5, 2, 2)
        );
        assert!(report.mismatched.is_empty() && report.failed.is_empty());
    }

    #[test]
    fn sample_mismatch_is_finding() {
        let hasher = table(&[(1, Ok("f".repeat(64)))]);
        let report = check_sample(&[entry(1)], 1, Some(1), &hasher);
        assert_eq!(report.matched, 0);
        assert_eq!(report.mismatched[0].actual, "f".repeat(64));
        assert_eq!(report.mismatched[0].expected, format!("{:064x}", 1));
    }

    #[test]
    fn sample_unreachable_source_is_net_error() {
        let hasher = table(&[(1, Err("timed out".into()))]);
        let report = check_sample(&[entry(1)], 1, Some(1), &hasher);
        assert_eq!(report.failed.len(), 1);
        assert!(report.failed[0].error.contains("timed out"));
        assert!(report.mismatched.is_empty());
    }

    #[test]
    fn sample_entry_without_source_fails_and_withdrawn_is_skipped() {
        let bare = Image {
            source: None,
            ..entry(1)
        };
        let mut gone = entry(2);
        gone.withdrawn = Some(crate::sources::Withdrawn {
            reason: None,
            date: None,
        });
        let report = check_sample(&[bare, gone], 5, Some(1), &table(&[]));
        assert_eq!(report.checked, 1);
        assert_eq!(report.failed[0].error, "entry has no source");
    }

    #[test]
    fn sample_same_seed_same_choice_and_distinct() {
        let first = pick_positions(100, 10, Some(42));
        assert_eq!(first, pick_positions(100, 10, Some(42)));
        assert_ne!(first, pick_positions(100, 10, Some(43)));
        let distinct: BTreeSet<usize> = first.iter().copied().collect();
        assert_eq!(distinct.len(), 10);
        assert!(first.iter().all(|position| *position < 100));
    }

    #[test]
    fn sample_count_above_length_takes_all() {
        assert_eq!(pick_positions(3, 10, Some(1)).len(), 3);
        assert!(pick_positions(0, 10, Some(1)).is_empty());
    }
}
