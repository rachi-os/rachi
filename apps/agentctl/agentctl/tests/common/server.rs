//! A tiny local stand-in for Anthropic's OAuth endpoints: fixed JSON for the usage and the
//! profile path, on a port of its own. Nothing here reaches the network.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Answers both endpoints.
    Healthy,
    /// Answers 401 to everything: the token is revoked.
    Revoked,
}

pub struct FakeAnthropic {
    pub url: String,
    mode: Arc<Mutex<Mode>>,
    requests: Arc<Mutex<Vec<(String, String)>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FakeAnthropic {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free local port");
        let url = format!("http://{}", listener.local_addr().expect("an address"));
        let mode = Arc::new(Mutex::new(Mode::Healthy));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (mode, requests, stop) = (mode.clone(), requests.clone(), stop.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    answer(stream, *mode.lock().unwrap(), &requests);
                }
            })
        };
        Self {
            url,
            mode,
            requests,
            stop,
            thread: Some(thread),
        }
    }

    pub fn set_mode(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
    }

    /// `(path, Authorization header)` of every request so far.
    pub fn requests(&self) -> Vec<(String, String)> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for FakeAnthropic {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.url.trim_start_matches("http://"));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn answer(stream: TcpStream, mode: Mode, requests: &Mutex<Vec<(String, String)>>) {
    let mut reader = BufReader::new(stream.try_clone().expect("a second handle"));
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
    let mut authorization = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("authorization")
        {
            authorization = value.trim().to_string();
        }
    }
    requests.lock().unwrap().push((path.clone(), authorization));
    let (status, body) = match (mode, path.as_str()) {
        (Mode::Revoked, _) => ("401 Unauthorized", json!({"error": "revoked"})),
        (_, "/api/oauth/usage") => ("200 OK", usage()),
        (_, "/api/oauth/profile") => ("200 OK", profile()),
        _ => ("404 Not Found", json!({})),
    };
    let body = body.to_string();
    let mut stream = stream;
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn usage() -> Value {
    json!({
        "five_hour": {"utilization": 25.0, "resets_at": "2099-01-01T05:00:00Z"},
        "seven_day": {"utilization": 40.0, "resets_at": "2099-01-05T00:00:00Z"},
    })
}

fn profile() -> Value {
    json!({
        "account": {"has_claude_max": true, "email": "someone@example.com"},
        "organization": {
            "name": "Fake org",
            "organization_type": "claude_max",
            "rate_limit_tier": "default_claude_max_5x",
            "billing_type": "stripe",
            "subscription_created_at": "2026-01-15T10:00:00Z",
            "has_extra_usage_enabled": false,
        },
    })
}
