use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

use rachi_wallpaper::hash::hex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::wire::{Answer, Request, read_request, write_answer};

struct FakeAsset {
    name: String,
    bytes: Vec<u8>,
}

struct FakeRelease {
    id: u64,
    tag: String,
    assets: Vec<FakeAsset>,
}

#[derive(Default)]
struct State {
    releases: Vec<FakeRelease>,
    uploads: Vec<(String, String, Vec<u8>)>,
    created_repos: Vec<String>,
}

/// A local GitHub for one repository: serves releases, assets (with `digest`) and their bytes, and
/// records what is written to it (asset uploads, new releases, new repositories). Nothing leaves
/// the machine.
pub struct FakeGithub {
    address: std::net::SocketAddr,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl FakeGithub {
    /// `repo` is `owner/name`, the one the REST paths are served for.
    pub fn start(repo: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free local port");
        let address = listener.local_addr().expect("a bound address");
        let state = Arc::new(Mutex::new(State::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, halt) = (state.clone(), stop.clone());
        let prefix = format!("/repos/{repo}");
        let base = format!("http://{address}");
        let worker = thread::spawn(move || {
            for stream in listener.incoming() {
                if halt.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(mut stream) = stream else { continue };
                let Some(request) = read_request(&mut stream) else {
                    continue;
                };
                let answer = answer(&request, &prefix, &base, &mut shared.lock().expect("state"));
                let _ = write_answer(&mut stream, &answer);
            }
        });
        Self {
            address,
            state,
            stop,
            worker: Some(worker),
        }
    }

    /// The base address for [`crate::GithubReleases::new`] (`url("")`) or any path under it.
    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("state")
    }

    /// Adds a release with assets given as `(name, bytes)`.
    pub fn add_release(&self, tag: &str, assets: &[(&str, &[u8])]) {
        add_release(&mut self.state(), tag, assets);
    }

    pub fn release_id(&self, tag: &str) -> Option<u64> {
        let state = self.state();
        state
            .releases
            .iter()
            .find(|release| release.tag == tag)
            .map(|release| release.id)
    }

    /// Every asset upload as `(release tag, asset name, bytes)`.
    pub fn uploads(&self) -> Vec<(String, String, Vec<u8>)> {
        self.state().uploads.clone()
    }

    /// The names of the repositories created through `POST /user/repos`.
    pub fn created_repos(&self) -> Vec<String> {
        self.state().created_repos.clone()
    }

    /// Sends a `POST` to the fake the way a writer would; returns the status line text.
    pub fn post(&self, target: &str, body: &[u8]) -> String {
        use std::io::{Read, Write};
        let mut stream = TcpStream::connect(self.address).expect("connect to the fake");
        let head = format!(
            "POST {target} HTTP/1.1\r\nHost: fake\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).expect("send");
        stream.write_all(body).expect("send");
        let mut reply = String::new();
        let _ = stream.read_to_string(&mut reply);
        reply.lines().next().unwrap_or_default().to_owned()
    }
}

impl Drop for FakeGithub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.address);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn add_release(state: &mut State, tag: &str, assets: &[(&str, &[u8])]) {
    let id = state.releases.len() as u64 + 1;
    state.releases.push(FakeRelease {
        id,
        tag: tag.to_owned(),
        assets: assets
            .iter()
            .map(|(name, bytes)| FakeAsset {
                name: (*name).to_owned(),
                bytes: bytes.to_vec(),
            })
            .collect(),
    });
}

fn answer(request: &Request, prefix: &str, base: &str, state: &mut State) -> Answer {
    let (path, query) = request
        .target
        .split_once('?')
        .unwrap_or((&request.target, ""));
    let json_answer = |value: Value| Answer::ok(value.to_string());
    match request.method.as_str() {
        "GET" => {
            if let Some(rest) = path.strip_prefix("/download/") {
                return download(state, rest);
            }
            let Some(rest) = path.strip_prefix(prefix) else {
                return Answer::status("404 Not Found");
            };
            match rest.trim_start_matches('/').split('/').collect::<Vec<_>>()[..] {
                ["releases"] => json_answer(Value::Array(
                    state
                        .releases
                        .iter()
                        .map(|release| json!({"id": release.id, "tag_name": release.tag}))
                        .collect(),
                )),
                ["releases", "tags", tag] => state
                    .releases
                    .iter()
                    .find(|release| release.tag == tag)
                    .map_or_else(
                        || Answer::status("404 Not Found"),
                        |release| json_answer(json!({"id": release.id, "tag_name": release.tag})),
                    ),
                ["releases", id, "assets"] => state
                    .releases
                    .iter()
                    .find(|release| release.id.to_string() == id)
                    .map_or_else(
                        || Answer::status("404 Not Found"),
                        |release| json_answer(asset_rows(release, base, page_of(query))),
                    ),
                _ => Answer::status("404 Not Found"),
            }
        }
        "POST" => write(request, path, query, prefix, state),
        _ => Answer::status("405 Method Not Allowed"),
    }
}

fn page_of(query: &str) -> usize {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("page="))
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

fn asset_rows(release: &FakeRelease, base: &str, page: usize) -> Value {
    const PAGE_SIZE: usize = 100;
    Value::Array(
        release
            .assets
            .iter()
            .skip((page - 1) * PAGE_SIZE)
            .take(PAGE_SIZE)
            .map(|asset| {
                json!({
                    "name": asset.name,
                    "digest": format!("sha256:{}", hex(&Sha256::digest(&asset.bytes))),
                    "browser_download_url": format!("{base}/download/{}/{}", release.tag, asset.name),
                })
            })
            .collect(),
    )
}

fn download(state: &State, rest: &str) -> Answer {
    let found = rest.split_once('/').and_then(|(tag, name)| {
        state
            .releases
            .iter()
            .find(|release| release.tag == tag)?
            .assets
            .iter()
            .find(|asset| asset.name == name)
    });
    found.map_or_else(
        || Answer::status("404 Not Found"),
        |asset| Answer::ok(asset.bytes.clone()),
    )
}

fn write(request: &Request, path: &str, query: &str, prefix: &str, state: &mut State) -> Answer {
    if path == "/user/repos" {
        let name = serde_json::from_slice::<Value>(&request.body)
            .ok()
            .and_then(|value| Some(value.get("name")?.as_str()?.to_owned()));
        let Some(name) = name else {
            return Answer::status("422 Unprocessable Entity");
        };
        state.created_repos.push(name);
        return Answer::status("201 Created");
    }
    let Some(rest) = path.strip_prefix(prefix) else {
        return Answer::status("404 Not Found");
    };
    match rest.trim_start_matches('/').split('/').collect::<Vec<_>>()[..] {
        ["releases", id, "assets"] => {
            let name = query.split('&').find_map(|pair| pair.strip_prefix("name="));
            let (Some(name), Some(release)) = (
                name,
                state
                    .releases
                    .iter_mut()
                    .find(|release| release.id.to_string() == id),
            ) else {
                return Answer::status("404 Not Found");
            };
            if release.assets.iter().any(|asset| asset.name == name) {
                return Answer::status("422 Unprocessable Entity");
            }
            release.assets.push(FakeAsset {
                name: name.to_owned(),
                bytes: request.body.clone(),
            });
            let tag = release.tag.clone();
            state
                .uploads
                .push((tag, name.to_owned(), request.body.clone()));
            Answer::status("201 Created")
        }
        _ => Answer::status("404 Not Found"),
    }
}
