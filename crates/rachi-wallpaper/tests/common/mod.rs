//! Shared by the parity tests: the fixture repository and the goldens the Python `wall` wrote for it
//! (`fixtures/make-goldens.sh`). A golden is `{args, exit_code, output}`; `output` is parsed JSON for `--json`
//! commands, else the printed text. Goldens are compared as JSON values, so key order does not matter.

use std::fs;
use std::path::{Path, PathBuf};

use rachi_agent::ExitCode;
use serde_json::Value;

pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// A copy of `fixtures/repo` that a test may write into; it is removed with the returned guard.
pub fn fixture_repo() -> (tempfile::TempDir, PathBuf) {
    let guard = tempfile::tempdir().expect("temp dir");
    let root = guard.path().to_path_buf();
    copy_tree(&fixtures_dir().join("repo"), &root);
    (guard, root)
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create dir");
    for entry in fs::read_dir(from).expect("read dir") {
        let entry = entry.expect("dir entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("copy file");
        }
    }
}

pub struct Golden {
    pub exit_code: i64,
    pub output: Value,
}

pub fn golden(name: &str) -> Golden {
    let path = fixtures_dir().join("goldens").join(format!("{name}.json"));
    let text =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let value: Value = serde_json::from_str(&text).expect("a golden is JSON");
    Golden {
        exit_code: value["exit_code"].as_i64().expect("golden exit_code"),
        output: value["output"].clone(),
    }
}

/// The exit code Python gave for the same outcome: it used 1 for problems and 4 for the network, Rust uses
/// the shared codes (`wallpaper.finding` is 4, `net.unavailable` is 1).
pub fn python_exit_code(code: ExitCode) -> i64 {
    match code {
        ExitCode::Ok => 0,
        ExitCode::ProblemsFound => 1,
        ExitCode::Failure => 4,
        other => i64::from(other.as_u8()),
    }
}

/// Asserts that `output` (JSON value, or `Value::String` for text) and the exit code equal the golden.
pub fn golden_matches_python(name: &str, exit_code: ExitCode, output: &Value) {
    let expected = golden(name);
    assert_eq!(
        python_exit_code(exit_code),
        expected.exit_code,
        "{name}: exit code"
    );
    assert_eq!(output, &expected.output, "{name}: output");
}
