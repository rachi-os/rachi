//! The fallback adapter's Rust half (experiment 8, part 3): a Unix socket that serves what a Quickshell
//! config cannot compute itself. One JSON request per line, one JSON reply per line. No Qt.
//!
//! - `{"get":"catalog","lang":"en"}` answers `{"catalog":{"id":"text"}}`.
//! - `{"get":"theme"}` answers `{"theme":{"color.bg.base":"#0B0D10",...}}` or `{"error":"..."}`.
//! - `{"watch":"theme"}` answers like `get` now and again after every change of the theme file.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::catalog::catalog_json;
use crate::theme::flatten;
use crate::watch::Watcher;

const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// The reply to `{"get":"theme"}`: the checked flat theme or the load error.
pub fn theme_reply(theme_file: &Path) -> String {
    let loaded = std::fs::read_to_string(theme_file)
        .map_err(|error| error.to_string())
        .and_then(|text| flatten(&text).map_err(|error| error.to_string()))
        .and_then(|flat| serde_json::from_str::<Value>(&flat).map_err(|error| error.to_string()));
    match loaded {
        Ok(flat) => json!({ "theme": flat }).to_string(),
        Err(message) => json!({ "error": message }).to_string(),
    }
}

/// The reply to one request line; `None` when the line is not a request this server knows.
pub fn reply_to(request: &str, theme_file: &Path) -> Option<String> {
    let request: Value = serde_json::from_str(request).ok()?;
    match (request["get"].as_str(), request["watch"].as_str()) {
        (Some("catalog"), _) => {
            let catalog: Value =
                serde_json::from_str(&catalog_json(request["lang"].as_str().unwrap_or("en")))
                    .ok()?;
            Some(json!({ "catalog": catalog }).to_string())
        }
        (Some("theme"), _) | (_, Some("theme")) => Some(theme_reply(theme_file)),
        _ => None,
    }
}

type SharedStream = Arc<Mutex<UnixStream>>;

fn send(stream: &SharedStream, reply: &str) -> bool {
    let Ok(mut stream) = stream.lock() else {
        return false;
    };
    writeln!(stream, "{reply}").is_ok()
}

fn serve_connection(stream: UnixStream, theme_file: PathBuf) {
    let Ok(reader_stream) = stream.try_clone() else {
        return;
    };
    let writer: SharedStream = Arc::new(Mutex::new(stream));
    let mut watchers = Vec::new();
    for line in BufReader::new(reader_stream).lines().map_while(Result::ok) {
        let Some(reply) = reply_to(&line, &theme_file) else {
            send(&writer, r#"{"error":"unknown request"}"#);
            continue;
        };
        send(&writer, &reply);
        if line.contains("\"watch\"") {
            let (writer, file) = (Arc::clone(&writer), theme_file.clone());
            watchers.push(Watcher::spawn(
                theme_file.clone(),
                POLL_INTERVAL,
                move || send(&writer, &theme_reply(&file)),
            ));
        }
    }
}

/// Accepts connections forever, one thread each.
pub fn serve(listener: UnixListener, theme_file: PathBuf) {
    for stream in listener.incoming().flatten() {
        let file = theme_file.clone();
        std::thread::spawn(move || serve_connection(stream, file));
    }
}

#[cfg(test)]
mod tests {
    use super::{reply_to, theme_reply};
    use std::path::Path;

    #[test]
    fn catalog_request_returns_the_catalog() {
        let reply = reply_to(r#"{"get":"catalog","lang":"en"}"#, Path::new("none")).unwrap();
        assert!(reply.contains(r#""catalog":{"hello":"Hello"#), "{reply}");
    }

    #[test]
    fn missing_theme_file_is_an_error_reply() {
        assert!(theme_reply(Path::new("/nonexistent/Theme.json")).starts_with(r#"{"error":"#));
    }

    #[test]
    fn unknown_request_has_no_reply() {
        assert!(reply_to(r#"{"get":"nothing"}"#, Path::new("none")).is_none());
        assert!(reply_to("not json", Path::new("none")).is_none());
    }
}
