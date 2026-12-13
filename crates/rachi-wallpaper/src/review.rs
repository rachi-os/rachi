//! `local/review.html`: a grid of previews of the inbox grouped by source (`review.py`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use rachi_agent::AgentError;
use schemars::JsonSchema;
use serde::Serialize;

use crate::entries::{Entry, entry_files, filled, list_entries, text_of};
use crate::error::io_failure;
use crate::object_store::local_dir;
use crate::rejected::load_records;

const STYLE: &str = "
body{margin:0;padding:24px;background:#14161a;color:#d8dbe0;font:14px/1.4 system-ui,sans-serif}
h1{font-size:20px;margin:0 0 4px}h2{font-size:16px;margin:32px 0 12px;border-bottom:1px solid #2a2e35;padding-bottom:6px}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(300px,1fr));gap:16px}
.card{background:#1d2026;border-radius:8px;overflow:hidden}.card img{display:block;width:100%;height:auto;aspect-ratio:16/9;object-fit:cover}
.body{padding:10px 12px}.title{font-weight:600;word-break:break-word}.meta{color:#9aa1ab;font-size:12px;margin-top:4px}
.bad{color:#e0a458}a{color:#7ab7ff}
";
const BYTES_PER_MEGABYTE: f64 = 1_048_576.0;

/// Where the page went and how many different images it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ReviewReport {
    pub path: String,
    pub images: usize,
}

/// HTML text with `& < > " '` escaped, like Python's `html.escape`.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#x27;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn relative(path: &Path, base: &Path) -> String {
    let shown = path.strip_prefix(base).unwrap_or(path);
    escape(&shown.display().to_string())
}

fn number_or_question(entry: &Entry, key: &str) -> String {
    entry.get(key).map_or_else(
        || "?".to_owned(),
        |value| match value.as_str() {
            Some(text) => text.to_owned(),
            None => value.to_string(),
        },
    )
}

fn megabytes(entry: &Entry) -> String {
    let bytes = entry
        .get("bytes")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    format!("{:.1}", bytes / BYTES_PER_MEGABYTE)
}

fn card(root: &Path, base: &Path, same: &[Entry]) -> String {
    let entry = &same[0];
    let files = entry_files(root, entry);
    let licence = text_of(entry, "licence").unwrap_or("unknown");
    let licence_class = if licence == "unknown" { "bad" } else { "" };
    let names: Vec<String> = same
        .iter()
        .map(|item| {
            format!(
                "{}/{}",
                text_of(item, "source").unwrap_or_default(),
                text_of(item, "name").unwrap_or_default()
            )
        })
        .collect();
    let screen = relative(&files.screen, base);
    let lines = [
        format!(
            "<div class=title>{}</div>",
            escape(text_of(entry, "name").unwrap_or_default())
        ),
        format!(
            "<div class=meta>{}</div>",
            escape(filled(entry, "title").unwrap_or_default())
        ),
        format!("<div class=meta>{}</div>", escape(&names.join(", "))),
        format!(
            "<div class=meta>author: {} · <span class='{licence_class}'>licence: {}</span></div>",
            escape(filled(entry, "author").unwrap_or("unknown")),
            escape(licence)
        ),
        format!(
            "<div class=meta>{}x{} · {} MB</div>",
            number_or_question(entry, "width"),
            number_or_question(entry, "height"),
            megabytes(entry)
        ),
        format!(
            "<div class=meta><a href=\"{}\">page</a> · <a href=\"{screen}\">screen</a> · <a href=\"{}\">original</a></div>",
            escape(text_of(entry, "page_url").unwrap_or_default()),
            relative(&files.original, base)
        ),
    ];
    format!(
        "<div class=card><a href=\"{screen}\"><img loading=lazy src=\"{}\"></a><div class=body>{}</div></div>",
        relative(&files.thumb, base),
        lines.concat()
    )
}

/// Entries that share a sha256 are one image; the ones without a sha256 are listed apart.
fn group_by_image(entries: Vec<Entry>) -> (Vec<Vec<Entry>>, Vec<Entry>) {
    let mut positions: BTreeMap<String, usize> = BTreeMap::new();
    let (mut images, mut orphans): (Vec<Vec<Entry>>, Vec<Entry>) = (Vec::new(), Vec::new());
    for entry in entries {
        let Some(sha) = filled(&entry, "sha256").map(str::to_owned) else {
            orphans.push(entry);
            continue;
        };
        match positions.get(&sha) {
            Some(position) => images[*position].push(entry),
            None => {
                positions.insert(sha, images.len());
                images.push(vec![entry]);
            }
        }
    }
    (images, orphans)
}

/// Writes `local/review.html` and says where and how many images it shows.
pub fn build(root: &Path) -> Result<ReviewReport, AgentError> {
    let base = local_dir(root);
    let (images, orphans) = group_by_image(list_entries(root));
    let mut sources: BTreeMap<String, Vec<&Vec<Entry>>> = BTreeMap::new();
    for same in &images {
        let source = text_of(&same[0], "source").unwrap_or_default().to_owned();
        sources.entry(source).or_default().push(same);
    }
    let mut parts = vec![format!(
        "<!doctype html><meta charset=utf-8><title>wall review</title><style>{STYLE}</style>"
    )];
    parts.push(format!(
        "<h1>Inbox review</h1><div class=meta>{} images from {} sources. {} rejected. Local only; nothing here is licensed for the set until `wall add`.</div>",
        images.len(),
        sources.len(),
        load_records(root).len()
    ));
    for (source, groups) in &sources {
        parts.push(format!(
            "<h2>{} ({})</h2><div class=grid>",
            escape(source),
            groups.len()
        ));
        parts.extend(groups.iter().map(|same| card(root, &base, same)));
        parts.push("</div>".to_owned());
    }
    if !orphans.is_empty() {
        parts.push("<h2>entries without an image</h2><ul>".to_owned());
        parts.extend(orphans.iter().map(|entry| {
            format!(
                "<li>{}/{}</li>",
                escape(text_of(entry, "source").unwrap_or_default()),
                escape(text_of(entry, "name").unwrap_or_default())
            )
        }));
        parts.push("</ul>".to_owned());
    }
    let target = base.join("review.html");
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| io_failure(parent, error))?;
    }
    fs::write(&target, parts.join("\n")).map_err(|error| io_failure(&target, error))?;
    Ok(ReviewReport {
        path: target.display().to_string(),
        images: images.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_store::inbox_dir;

    const SHA: &str = "ab11111111111111111111111111111111111111111111111111111111111111";

    fn put(root: &Path, source: &str, name: &str, meta: &serde_json::Value) {
        let dir = inbox_dir(root).join(source).join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("meta.json"), meta.to_string()).unwrap();
    }

    fn page(root: &Path) -> String {
        fs::read_to_string(local_dir(root).join("review.html")).unwrap()
    }

    #[test]
    fn review_html_escapes_titles() {
        let root = tempfile::tempdir().unwrap();
        put(
            root.path(),
            "pexels",
            "a-001",
            &serde_json::json!({"name": "a-001", "sha256": SHA, "ext": "png",
                "title": "<b>Tom & \"Jerry\"</b>", "author": "O'Neil",
                "page_url": "https://x.example/?a=1&b=\"2\""}),
        );
        build(root.path()).unwrap();
        let html = page(root.path());
        assert!(html.contains("&lt;b&gt;Tom &amp; &quot;Jerry&quot;&lt;/b&gt;"));
        assert!(html.contains("O&#x27;Neil"));
        assert!(html.contains("href=\"https://x.example/?a=1&amp;b=&quot;2&quot;\""));
        assert!(!html.contains("<b>Tom"));
        assert!(html.contains(&format!("src=\"objects/ab/{SHA}.thumb.webp\"")));
        assert!(html.contains(&format!("href=\"objects/ab/{SHA}.png\"")));
    }

    #[test]
    fn review_counts_images() {
        let root = tempfile::tempdir().unwrap();
        for (source, name, sha) in [
            ("pexels", "a-001", SHA),
            ("unsplash", "a-002", SHA),
            (
                "pexels",
                "b-001",
                "cd22222222222222222222222222222222222222222222222222222222222222",
            ),
        ] {
            put(
                root.path(),
                source,
                name,
                &serde_json::json!({"name": name, "sha256": sha}),
            );
        }
        put(
            root.path(),
            "pexels",
            "empty-001",
            &serde_json::json!({"name": "empty-001"}),
        );
        let report = build(root.path()).unwrap();
        assert_eq!(report.images, 2);
        assert!(report.path.ends_with("local/review.html"));
        let html = page(root.path());
        assert!(html.contains("2 images from 1 sources. 0 rejected."));
        assert!(html.contains("<h2>pexels (2)</h2>"));
        assert!(html.contains("pexels/a-001, unsplash/a-002"));
        assert!(html.contains("<li>pexels/empty-001</li>"));
        assert!(html.contains("class='bad'"));
    }
}
