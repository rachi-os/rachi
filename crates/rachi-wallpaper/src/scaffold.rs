//! The files of a new, blank wallpapers repository, and the one template of its CI workflow.
//!
//! `repo new` pushes these files; the CI of the shared repository is meant to use [`ci_workflow`] too, so that
//! there is one text of the checks. The checks are the Rust tool's (`rachi wallpaper repo verify`), not Python.

use crate::stores::{BUILT_IN_SOURCES, DEFAULT_NAME, WALL_FILE};

pub const README_FILE: &str = "README.md";
pub const CI_FILE: &str = ".github/workflows/ci.yml";
const INSTALL_SOURCE: &str = "https://github.com/rachi-os/rachi";

/// One file of the new repository: its path in the repository and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaffoldFile {
    pub path: String,
    pub content: String,
}

/// The text of the CI workflow: read-only checks of a pull request and of the main branch.
pub fn ci_workflow() -> String {
    format!(
        "# Checks of a pull request and of main. Read-only: nothing here uploads to a release or writes to the repository.
# Images are never downloaded here: the releases are compared by the assets' digest.
name: ci

on:
  pull_request:
  push:
    branches: [main]
  workflow_dispatch:

permissions:
  contents: read

concurrency:
  group: ci-${{{{ github.ref }}}}
  cancel-in-progress: true

jobs:
  sources:
    name: licences and releases
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Install rachi
        run: cargo install --git {INSTALL_SOURCE} rachi --locked
      - name: Licences
        run: rachi wallpaper repo verify --clone . --licences
      - name: Release assets match sources.toml
        env:
          GH_TOKEN: ${{{{ github.token }}}}
        run: rachi wallpaper repo verify --clone . --releases
"
    )
}

fn sources_text() -> String {
    "# The list of every image of the sets: the source of truth. Entries are written by `rachi wallpaper maint add`.\n"
        .to_owned()
}

fn wall_text(slug: &str, private: bool) -> String {
    let visibility = if private { "private" } else { "public" };
    format!(
        "# Network politeness and stores of `rachi wallpaper maint`. Only this repository is listed.
[throttle]
default = 2.0
jitter = 0.2

[[store]]
name = \"{DEFAULT_NAME}\"
repo = \"{slug}\"
sources = \"{BUILT_IN_SOURCES}\"
visibility = \"{visibility}\"
licences = \"open\"
"
    )
}

fn readme_text(slug: &str) -> String {
    let name = slug.rsplit('/').next().unwrap_or(slug);
    format!(
        "# {name}

A wallpapers repository for [RachiOS](https://github.com/rachi-os/rachi), of the same layout as
`rachi-os/rachi-wallpapers`: `sources.toml` lists the images, the files live in `objects-<hex>` releases and each
set is a `set-YYYY.MM` release with a `catalog.json`.

Follow it with `rachi wallpaper repo add {slug}`. Add images with `rachi wallpaper maint add`, upload them with
`rachi wallpaper maint publish`, check the clone with `rachi wallpaper repo verify --clone .`.
"
    )
}

/// The files of a blank repository `slug` (`owner/name`): an empty sources file, a `wall.toml` that lists only
/// this repository, a README and the CI workflow. No release.
pub fn blank_files(slug: &str, private: bool) -> Vec<ScaffoldFile> {
    [
        (BUILT_IN_SOURCES, sources_text()),
        (WALL_FILE, wall_text(slug, private)),
        (README_FILE, readme_text(slug)),
        (CI_FILE, ci_workflow()),
    ]
    .into_iter()
    .map(|(path, content)| ScaffoldFile {
        path: path.to_owned(),
        content,
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SourcesFile, get_store};

    #[test]
    fn the_blank_files_are_a_clone_the_tool_reads() {
        let folder = tempfile::tempdir().unwrap();
        for file in blank_files("ann/walls", false) {
            let target = folder.path().join(&file.path);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(target, file.content).unwrap();
        }
        let store = get_store(folder.path(), None).unwrap();
        assert_eq!(store.repo, "ann/walls");
        let sources = SourcesFile::read(&folder.path().join(&store.sources)).unwrap();
        assert!(sources.images().is_empty());
    }

    #[test]
    fn the_workflow_runs_the_rust_checks_and_no_python() {
        let text = ci_workflow();
        assert!(text.contains("rachi wallpaper repo verify --clone . --licences"));
        assert!(text.contains("${{ github.token }}"));
        assert!(!text.contains("python") && !text.contains("./wall"));
    }
}
