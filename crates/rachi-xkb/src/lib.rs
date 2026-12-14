//! The xkb data of the system, read as text: the layout list (`rules/base.lst`) and the keys of a
//! layout (`symbols/<layout>`), for `rachi kbd list|preview` and for the check of a layout name.
//!
//! Pure Rust on purpose: libxkbcommon is a C library and would bring a second build dependency for
//! what is two small text formats. The caller gives the data directory (`SystemPaths::xkb_dir`);
//! the crate has no path of its own.

mod error;
mod geometry;
mod keysym;
mod lst;
mod preview;
mod symbols;

use std::path::{Path, PathBuf};

pub use error::XkbError;
pub use lst::{LayoutInfo, VariantInfo};
pub use preview::{Preview, PreviewKey};

/// A reference to one layout of the data: its name and an optional variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutRef<'name> {
    pub layout: &'name str,
    pub variant: Option<&'name str>,
}

/// An xkb data directory.
#[derive(Clone, Debug)]
pub struct XkbData {
    dir: PathBuf,
}

impl XkbData {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Every layout with its variants, in the order of the list.
    pub fn list(&self) -> Result<Vec<LayoutInfo>, XkbError> {
        lst::parse(&self.read("rules/base.lst")?)
    }

    /// Refuses the first layout or variant the data does not know.
    pub fn check(&self, wanted: &[LayoutRef<'_>]) -> Result<(), XkbError> {
        let known = self.list()?;
        for reference in wanted {
            lst::find(&known, reference)?;
        }
        Ok(())
    }

    /// The keys of a layout, with the labels of each level, on the geometry of an ANSI keyboard.
    pub fn preview(&self, reference: &LayoutRef<'_>) -> Result<Preview, XkbError> {
        let known = self.list()?;
        let info = lst::find(&known, reference)?;
        let keys = symbols::resolve(self, reference)?;
        Ok(preview::build(info, reference.variant, &keys))
    }

    pub(crate) fn read(&self, relative: &str) -> Result<String, XkbError> {
        let path = self.dir.join(relative);
        std::fs::read_to_string(&path).map_err(|cause| XkbError::Unreadable {
            path: path.display().to_string(),
            cause: cause.to_string(),
        })
    }

    pub(crate) fn read_symbols(&self, file: &str) -> Option<String> {
        let plain = !file.is_empty()
            && file
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
        if !plain {
            return None;
        }
        self.read(&format!("symbols/{file}")).ok()
    }
}
