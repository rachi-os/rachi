//! `layout-positions.json`: the floating positions remembered by `app_id`,
//! kept between runs. The only file I/O of the layout model; the pure state
//! knows nothing of it. Path: `UserPaths::layout_positions`.
//!
//! ```json
//! { "schemaVersion": 1, "positions": { "foot": { "x": 120, "y": 80 } } }
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rachi_host::{Host, Result};
use serde::{Deserialize, Serialize};

use crate::model::Point;

/// The version this build reads and writes.
pub const POSITIONS_SCHEMA_VERSION: u32 = 1;

const FILE_MODE: u32 = 0o600;
const REFUSED_SUFFIX: &str = "refused";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PositionsFile {
    schema_version: u32,
    positions: BTreeMap<String, Point>,
}

/// What loading found. Positions are a convenience, so a file that cannot be
/// used is a warning, not an error: the daemon starts with no positions, says
/// why, and keeps the bad file aside (`<name>.refused`) so a later save does
/// not destroy it (a newer build's file in particular).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct LoadedPositions {
    pub positions: BTreeMap<String, Point>,
    pub warning: Option<String>,
}

/// Reads the file. A missing file is empty and quiet; a corrupt file or one
/// of another schema version is moved aside and reported in `warning`. Only
/// a failure of the host itself (read, rename) is an `Err`.
pub fn load_positions(host: &mut dyn Host, path: &Path) -> Result<LoadedPositions> {
    let Some(bytes) = host.read(path)? else {
        return Ok(LoadedPositions::default());
    };
    let problem = match serde_json::from_slice::<PositionsFile>(&bytes) {
        Ok(file) if file.schema_version == POSITIONS_SCHEMA_VERSION => {
            return Ok(LoadedPositions {
                positions: file.positions,
                warning: None,
            });
        }
        Ok(file) => format!(
            "schemaVersion {} is not the supported {POSITIONS_SCHEMA_VERSION}",
            file.schema_version
        ),
        Err(cause) => format!("not readable: {cause}"),
    };
    let aside = refused_path(path);
    host.rename(path, &aside)?;
    Ok(LoadedPositions {
        positions: BTreeMap::new(),
        warning: Some(format!(
            "{}: {problem}; starting with no remembered positions, the file is kept as {}",
            path.display(),
            aside.display()
        )),
    })
}

/// Writes the positions atomically (temporary file, rename).
pub fn save_positions(
    host: &mut dyn Host,
    path: &Path,
    positions: &BTreeMap<String, Point>,
) -> Result<()> {
    let file = PositionsFile {
        schema_version: POSITIONS_SCHEMA_VERSION,
        positions: positions.clone(),
    };
    let mut text = serde_json::to_string_pretty(&file)
        .map_err(|cause| rachi_host::HostError::new("encode positions", cause))?;
    text.push('\n');
    host.write_atomic(path, text.as_bytes(), FILE_MODE)
}

fn refused_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(REFUSED_SUFFIX);
    PathBuf::from(name)
}
