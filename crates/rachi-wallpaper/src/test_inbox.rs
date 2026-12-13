//! A scratch wallpapers clone for unit tests: inbox entries with their objects, no real images.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

pub struct Scratch {
    guard: tempfile::TempDir,
}

pub struct Shape<'a> {
    pub name: &'a str,
    pub genre: &'a str,
    pub licence: &'a str,
    pub size: (u32, u32),
}

impl<'a> Shape<'a> {
    pub fn new(name: &'a str, genre: &'a str) -> Self {
        Self {
            name,
            genre,
            licence: "CC0-1.0",
            size: (3840, 2160),
        }
    }
}

impl Scratch {
    pub fn new() -> Self {
        let guard = tempfile::tempdir().expect("temp dir");
        fs::write(guard.path().join("sources.toml"), "# test list\n").expect("sources");
        Self { guard }
    }

    pub fn root(&self) -> &Path {
        self.guard.path()
    }

    pub fn sources_text(&self) -> String {
        fs::read_to_string(self.root().join("sources.toml")).expect("sources")
    }

    /// The sha256 is made from the name, so every entry has its own object.
    pub fn sha_of(name: &str) -> String {
        format!(
            "{:0<64}",
            name.bytes()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        )
    }

    pub fn inbox(&self, shape: &Shape) -> PathBuf {
        let sha = Self::sha_of(shape.name);
        let folder = self.root().join("local/inbox/test").join(shape.name);
        fs::create_dir_all(&folder).expect("inbox folder");
        let meta: Value = json!({
            "name": shape.name, "genre": shape.genre, "title": format!("Title of {}", shape.name),
            "author": "Ann", "licence": shape.licence, "page_url": "https://example.org/1",
            "sha256": sha, "ext": "jpg", "width": shape.size.0, "height": shape.size.1,
        });
        fs::write(folder.join("meta.json"), meta.to_string()).expect("meta");
        let objects = self.root().join("local/objects").join(&sha[..2]);
        fs::create_dir_all(&objects).expect("objects");
        fs::write(objects.join(format!("{sha}.jpg")), b"original").expect("original");
        fs::write(
            objects.join(format!("{sha}.json")),
            json!({"ext": "jpg"}).to_string(),
        )
        .expect("info");
        folder
    }
}
