//! Download allowances that ran out: the marker in an error page and `quota.json`, which remembers
//! until when a host is left alone (host to Unix time), so the next run does not ask again.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use rachi_agent::AgentError;
use rachi_wallpaper::write_json_atomic;

/// How long a host stays untouched after it said the allowance is used up.
pub const QUOTA_PAUSE_SECONDS: f64 = 12.0 * 3600.0;

const QUOTA_MARKERS: [&str; 1] = ["лимит скачиваний"];

/// True when an error page says the download allowance is used up (zastavok.net after its anonymous limit).
pub fn quota_exhausted(body: &[u8]) -> bool {
    let text = String::from_utf8_lossy(body).to_lowercase();
    QUOTA_MARKERS.iter().any(|marker| text.contains(marker))
}

/// Host to the Unix time until which it is left alone. A missing or broken file is an empty map.
pub fn read_quota(path: &Path) -> BTreeMap<String, f64> {
    let Some(text) = fs::read_to_string(path).ok() else {
        return BTreeMap::new();
    };
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str(&text) else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(host, until)| until.as_f64().map(|seconds| (host, seconds)))
        .collect()
}

pub fn write_quota(path: &Path, quota: &BTreeMap<String, f64>) -> Result<(), AgentError> {
    write_json_atomic(path, quota)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_is_found_in_any_case() {
        assert!(quota_exhausted(
            "Ошибка: ЛИМИТ скачиваний исчерпан".as_bytes()
        ));
        assert!(!quota_exhausted(b"Not found"));
    }

    #[test]
    fn quota_file_round_trips_and_a_broken_one_is_empty() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("quota.json");
        assert!(read_quota(&path).is_empty());
        let quota = BTreeMap::from([("a.example".to_owned(), 5000.5)]);
        write_quota(&path, &quota).unwrap();
        assert_eq!(read_quota(&path), quota);
        fs::write(&path, "[1, 2").unwrap();
        assert!(read_quota(&path).is_empty());
        fs::write(&path, r#"{"a.example": "soon", "b.example": 7}"#).unwrap();
        assert_eq!(
            read_quota(&path),
            BTreeMap::from([("b.example".to_owned(), 7.0)])
        );
    }
}
