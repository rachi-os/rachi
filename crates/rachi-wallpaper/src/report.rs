//! The report of `verify`: its parts, the text and JSON forms and the exit decision (`verify.py`).

use std::fmt::Write as _;

use rachi_agent::ExitCode;
use schemars::JsonSchema;
use serde::Serialize;

use crate::licences::LicenceReport;
use crate::releases::{ReleaseMismatch, ReleaseReport};
use crate::sample::SampleReport;

/// The parts that were asked for, then `ok`; the key order is the one of the Python tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct VerifyReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub licences: Option<LicenceReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub releases: Option<ReleaseReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample: Option<SampleReport>,
    pub ok: bool,
}

impl VerifyReport {
    pub fn new(
        licences: Option<LicenceReport>,
        releases: Option<ReleaseReport>,
        sample: Option<SampleReport>,
    ) -> Self {
        let mut report = Self {
            licences,
            releases,
            sample,
            ok: true,
        };
        report.ok = report.exit_code() == ExitCode::Ok;
        report
    }

    /// Problems found (a forbidden licence, a differing digest, a differing hash) are `ProblemsFound`
    /// (`wallpaper.finding`); a sample whose sources could not be read, and nothing worse, is `Failure`
    /// (`net.unavailable`); otherwise `Ok`.
    pub fn exit_code(&self) -> ExitCode {
        let problems = self
            .licences
            .as_ref()
            .is_some_and(|part| !part.forbidden.is_empty())
            || self
                .releases
                .as_ref()
                .is_some_and(|part| !part.mismatched.is_empty())
            || self
                .sample
                .as_ref()
                .is_some_and(|part| !part.mismatched.is_empty());
        if problems {
            ExitCode::ProblemsFound
        } else if self
            .sample
            .as_ref()
            .is_some_and(|part| !part.failed.is_empty())
        {
            ExitCode::Failure
        } else {
            ExitCode::Ok
        }
    }

    /// How many problems the report holds, for the `count` detail of `wallpaper.finding`.
    pub fn problem_count(&self) -> usize {
        let licences = self
            .licences
            .as_ref()
            .map_or(0, |part| part.forbidden.len());
        let releases = self
            .releases
            .as_ref()
            .map_or(0, |part| part.mismatched.len());
        let sample = self.sample.as_ref().map_or(0, |part| part.mismatched.len());
        licences + releases + sample
    }

    /// Pretty JSON with two-space indent, as `json.dumps(indent=2)`.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// The text form, one line per finding and one summary line per part, ending with `ok` or `not ok`.
    pub fn to_text(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        if let Some(part) = &self.licences {
            for finding in &part.forbidden {
                lines.push(format!("forbidden {}: {}", finding.id, finding.problem));
            }
            lines.push(format!(
                "licences: {} checked, {} forbidden, {} owner exceptions",
                part.checked,
                part.forbidden.len(),
                part.owner_exceptions
            ));
        }
        if let Some(part) = &self.releases {
            for item in &part.missing {
                lines.push(format!(
                    "missing   {}/{}.* ({}): not uploaded yet",
                    item.release, item.sha256, item.id
                ));
            }
            for item in &part.mismatched {
                lines.push(match item {
                    ReleaseMismatch::NoSha { id, problem } => format!("mismatch  {id}: {problem}"),
                    ReleaseMismatch::Digest { id, digest, .. } => {
                        format!(
                            "mismatch  {id}: {}",
                            digest.as_deref().unwrap_or("no digest")
                        )
                    }
                });
            }
            lines.push(format!(
                "releases: {} checked, {} match, {} missing, {} mismatched",
                part.checked,
                part.ok,
                part.missing.len(),
                part.mismatched.len()
            ));
        }
        if let Some(part) = &self.sample {
            for item in &part.mismatched {
                lines.push(format!(
                    "mismatch  {}: source gives {}, expected {}",
                    item.id, item.actual, item.expected
                ));
            }
            for item in &part.failed {
                lines.push(format!("failed    {}: {}", item.id, item.error));
            }
            lines.push(format!(
                "sample: {} of {} checked, {} match, {} mismatched, {} failed",
                part.checked,
                part.requested,
                part.matched,
                part.mismatched.len(),
                part.failed.len()
            ));
        }
        let mut text = lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        let _ = write!(text, "{}", if self.ok { "ok" } else { "not ok" });
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::licences::Finding;
    use crate::releases::MissingAsset;
    use crate::sample::{SampleFailure, SampleMismatch};

    fn licences(forbidden: usize) -> LicenceReport {
        LicenceReport {
            checked: 4,
            forbidden: (0..forbidden)
                .map(|number| Finding {
                    id: format!("x-{number}"),
                    problem: "bad".into(),
                })
                .collect(),
            owner_exceptions: 1,
        }
    }

    fn sample(mismatched: usize, failed: usize) -> SampleReport {
        SampleReport {
            requested: 3,
            checked: 3,
            matched: 3 - mismatched - failed,
            mismatched: (0..mismatched)
                .map(|number| SampleMismatch {
                    id: format!("m-{number}"),
                    source: "https://s".into(),
                    expected: "aa".into(),
                    actual: "bb".into(),
                })
                .collect(),
            failed: (0..failed)
                .map(|number| SampleFailure {
                    id: format!("f-{number}"),
                    error: "down".into(),
                })
                .collect(),
        }
    }

    #[test]
    fn exit_decision_follows_verify_py() {
        assert_eq!(
            VerifyReport::new(None, None, None).exit_code(),
            ExitCode::Ok
        );
        let forbidden = VerifyReport::new(Some(licences(1)), None, None);
        assert_eq!(forbidden.exit_code(), ExitCode::ProblemsFound);
        assert!(!forbidden.ok);
        let unreachable = VerifyReport::new(Some(licences(0)), None, Some(sample(0, 1)));
        assert_eq!(unreachable.exit_code(), ExitCode::Failure);
        let both = VerifyReport::new(None, None, Some(sample(1, 1)));
        assert_eq!(both.exit_code(), ExitCode::ProblemsFound);
        assert_eq!(both.problem_count(), 1);
    }

    #[test]
    fn report_text_lines() {
        let releases = ReleaseReport {
            checked: 2,
            ok: 0,
            missing: vec![MissingAsset {
                id: "a".into(),
                release: "objects-a".into(),
                sha256: "ab".into(),
            }],
            mismatched: vec![ReleaseMismatch::NoSha {
                id: "b".into(),
                problem: "entry has no sha256".into(),
            }],
        };
        let report = VerifyReport::new(Some(licences(1)), Some(releases), Some(sample(1, 1)));
        assert_eq!(
            report.to_text(),
            "forbidden x-0: bad\n\
             licences: 4 checked, 1 forbidden, 1 owner exceptions\n\
             missing   objects-a/ab.* (a): not uploaded yet\n\
             mismatch  b: entry has no sha256\n\
             releases: 2 checked, 0 match, 1 missing, 1 mismatched\n\
             mismatch  m-0: source gives bb, expected aa\n\
             failed    f-0: down\n\
             sample: 3 of 3 checked, 1 match, 1 mismatched, 1 failed\n\
             not ok"
        );
        assert_eq!(VerifyReport::new(None, None, None).to_text(), "ok");
    }

    #[test]
    fn report_json_keeps_python_key_order_and_skips_absent_parts() {
        let json = VerifyReport::new(Some(licences(0)), None, None).to_json();
        let keys: Vec<&str> = json
            .lines()
            .filter(|line| line.starts_with("  \""))
            .collect();
        assert!(keys[0].starts_with("  \"licences\""));
        assert_eq!(keys.last().copied(), Some("  \"ok\": true"));
        assert!(!json.contains("releases"));
    }
}
