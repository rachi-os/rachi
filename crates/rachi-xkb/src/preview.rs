//! The answer of `rachi kbd preview`: every key of the alphanumeric block, placed and labelled.

use schemars::JsonSchema;
use serde::Serialize;

use crate::geometry::ROWS;
use crate::keysym::label;
use crate::lst::LayoutInfo;
use crate::symbols::Keys;

#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct PreviewKey {
    /// The xkb name of the key: `AD01`.
    pub key: String,
    /// The left edge in key units, counted from the left edge of the block.
    pub x: f32,
    /// The row, 0 on top.
    pub row: u32,
    /// What each level shows: base, shift, then the levels of AltGr. Empty for a key the layout does not define.
    pub levels: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Preview {
    pub layout: String,
    pub variant: Option<String>,
    pub description: String,
    pub keys: Vec<PreviewKey>,
}

pub fn build(info: &LayoutInfo, variant: Option<&str>, symbols: &Keys) -> Preview {
    let mut keys = Vec::new();
    for (row, geometry) in (0u32..).zip(ROWS.iter()) {
        for (column, name) in (0u8..).zip(geometry.keys) {
            keys.push(PreviewKey {
                key: (*name).to_owned(),
                x: geometry.offset + f32::from(column),
                row,
                levels: symbols
                    .get(*name)
                    .map(|levels| levels.iter().map(|level| label(level)).collect())
                    .unwrap_or_default(),
            });
        }
    }
    let description = variant
        .and_then(|name| info.variants.iter().find(|known| known.name == name))
        .map_or_else(
            || info.description.clone(),
            |known| known.description.clone(),
        );
    Preview {
        layout: info.name.clone(),
        variant: variant.map(str::to_owned),
        description,
        keys,
    }
}
