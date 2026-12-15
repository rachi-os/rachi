//! The per-generation symlinks of the shell (05.3).

use std::fs;
use std::path::Path;

use rachi_plugin::generations::Generations;
use rachi_plugin::installed::{InstalledPlugin, Scan};
use rachi_plugin::manifest::Manifest;
use rachi_plugin::receipt::Receipt;
use tempfile::TempDir;

const MANIFEST: &str = include_str!("fixtures/manifest-05-3.json");

fn plugin(root: &Path, id: &str) -> InstalledPlugin {
    let directory = root.join("plugins").join(id);
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("marker"), id).unwrap();
    let receipt = Receipt {
        schema_version: 1,
        id: id.to_owned(),
        version: "1.0.0".to_owned(),
        files: Vec::new(),
        components: Vec::new(),
    };
    InstalledPlugin {
        id: id.to_owned(),
        version: "1.0.0".to_owned(),
        directory,
        manifest: Manifest::parse(MANIFEST).unwrap(),
        receipt,
    }
}

fn scan_of(root: &Path, ids: &[&str]) -> Scan {
    Scan {
        loaded: ids.iter().map(|id| plugin(root, id)).collect(),
        findings: Vec::new(),
    }
}

#[test]
fn new_generation_on_revision_change() {
    let root = TempDir::new().unwrap();
    let loads = root.path().join("run/rachi/plugin-loads");
    let mut generations = Generations::start(&loads).unwrap();
    let scan = scan_of(root.path(), &["alpha", "beta"]);

    let first = generations.advance(1, &scan).unwrap().unwrap();
    assert_eq!(first, 1);
    assert_eq!(
        fs::read_to_string(generations.path_of(1, "alpha").join("marker")).unwrap(),
        "alpha"
    );
    assert_eq!(
        fs::read_link(generations.path_of(1, "beta")).unwrap(),
        root.path().join("plugins/beta")
    );

    assert_eq!(generations.advance(1, &scan).unwrap(), None);
    assert_eq!(generations.current(), Some(1));

    let only_alpha = scan_of(root.path(), &["alpha"]);
    assert_eq!(generations.advance(2, &only_alpha).unwrap(), Some(2));
    assert_eq!(generations.current(), Some(2));
    assert!(generations.path_of(2, "alpha").exists());
    assert!(!generations.path_of(2, "beta").exists());
    assert!(
        generations.path_of(1, "alpha").exists(),
        "the old generation stays while the shell uses it"
    );
}

#[test]
fn old_generation_removed_after_release() {
    let root = TempDir::new().unwrap();
    let loads = root.path().join("loads");
    let mut generations = Generations::start(&loads).unwrap();
    let scan = scan_of(root.path(), &["alpha"]);
    generations.advance(1, &scan).unwrap();
    generations.advance(2, &scan).unwrap();

    assert!(!generations.release(2).unwrap(), "the current one is kept");
    assert!(loads.join("g2").exists());

    assert!(generations.release(1).unwrap());
    assert!(!loads.join("g1").exists());
    assert!(
        !generations.release(1).unwrap(),
        "released twice is a no-op"
    );
    assert!(
        root.path().join("plugins/alpha/marker").exists(),
        "the plugin itself is never touched"
    );
}

#[test]
fn generations_vanish_with_runtime_dir() {
    let root = TempDir::new().unwrap();
    let runtime = root.path().join("run");
    let loads = runtime.join("rachi/plugin-loads");
    let scan = scan_of(root.path(), &["alpha"]);
    let mut generations = Generations::start(&loads).unwrap();
    generations.advance(1, &scan).unwrap();
    drop(generations);

    let mut next_session = Generations::start(&loads).unwrap();
    assert!(
        !loads.join("g1").exists(),
        "a stale generation is cleared at start"
    );
    assert_eq!(next_session.advance(1, &scan).unwrap(), Some(1));

    fs::remove_dir_all(&runtime).unwrap();
    assert!(!loads.exists());
    assert!(root.path().join("plugins/alpha/marker").exists());
}

#[test]
fn open_resumes_the_session_of_a_one_shot_helper() {
    let root = TempDir::new().unwrap();
    let loads = root.path().join("loads");
    let scan = scan_of(root.path(), &["alpha"]);
    let mut first_call = Generations::open(&loads).unwrap();
    assert_eq!(first_call.advance(7, &scan).unwrap(), Some(1));
    drop(first_call);

    let mut second_call = Generations::open(&loads).unwrap();
    assert_eq!(second_call.current(), Some(1));
    assert_eq!(second_call.advance(7, &scan).unwrap(), None);
    assert_eq!(second_call.advance(8, &scan).unwrap(), Some(2));
    drop(second_call);

    let mut third_call = Generations::open(&loads).unwrap();
    assert_eq!(third_call.current(), Some(2));
    assert!(third_call.release(1).unwrap(), "g1 was in use at the time");
    assert!(!loads.join("g1").exists());
}
