//! What the install places and where. The destination follows the kind of the content, never a
//! path the manifest asks for (05.3).

use std::fmt;
use std::path::{Component, Path};

/// What a file of a plugin is, for the install.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    Manifest,
    Qml,
    Resource,
    /// Anything under `service/`: the binaries and files of the plugin's services.
    Service,
}

/// Why a path is not placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Absolute,
    ParentComponent,
    Symlink,
    NotRegular,
    UnknownKind,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Absolute => "absolute",
            Self::ParentComponent => "parent_component",
            Self::Symlink => "symlink",
            Self::NotRegular => "not_regular",
            Self::UnknownKind => "unknown_kind",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

const SERVICE_DIR: &str = "service";
const MANIFEST_FILE: &str = "manifest.json";
const QML_EXTENSIONS: &[&str] = &["qml", "js", "mjs"];
const QML_NAMES: &[&str] = &["qmldir"];
const RESOURCE_EXTENSIONS: &[&str] = &[
    "json", "svg", "png", "jpg", "jpeg", "webp", "ttf", "otf", "md", "txt",
];
const RESOURCE_NAMES: &[&str] = &["LICENSE", "README", "AGENTS.md"];

/// The kind of the file at `relative` (a path inside the plugin, `/` separated), or why the
/// install refuses it. The path is checked as text: no absolute path, no `..`.
pub fn classify(relative: &str) -> Result<Content, Reason> {
    let path = Path::new(relative);
    let mut names = Vec::new();
    for component in path.components() {
        match component {
            Component::RootDir | Component::Prefix(_) => return Err(Reason::Absolute),
            Component::ParentDir => return Err(Reason::ParentComponent),
            Component::CurDir => {}
            Component::Normal(name) => names.push(name.to_string_lossy().into_owned()),
        }
    }
    let Some(file_name) = names.last() else {
        return Err(Reason::UnknownKind);
    };
    if names.len() > 1 && names[0] == SERVICE_DIR {
        return Ok(Content::Service);
    }
    if names.len() == 1 && file_name == MANIFEST_FILE {
        return Ok(Content::Manifest);
    }
    let extension = path
        .extension()
        .map(|found| found.to_string_lossy().into_owned())
        .unwrap_or_default();
    if QML_EXTENSIONS.contains(&extension.as_str()) || QML_NAMES.contains(&file_name.as_str()) {
        Ok(Content::Qml)
    } else if RESOURCE_EXTENSIONS.contains(&extension.as_str())
        || RESOURCE_NAMES.contains(&file_name.as_str())
    {
        Ok(Content::Resource)
    } else {
        Err(Reason::UnknownKind)
    }
}
