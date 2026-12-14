//! `rules/base.lst`: sections introduced by `! layout`, `! variant`, ...; one entry per line,
//! `  name  description`. A variant's description starts with `<layout>: `.

use schemars::JsonSchema;
use serde::Serialize;

use crate::{LayoutRef, XkbError};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct VariantInfo {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LayoutInfo {
    pub name: String,
    pub description: String,
    pub variants: Vec<VariantInfo>,
}

pub fn parse(text: &str) -> Result<Vec<LayoutInfo>, XkbError> {
    let mut layouts: Vec<LayoutInfo> = Vec::new();
    let mut section = "";
    for line in text.lines() {
        if let Some(title) = line.strip_prefix('!') {
            section = title.trim();
            continue;
        }
        let Some((name, rest)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let description = rest.trim();
        match section {
            "layout" => layouts.push(LayoutInfo {
                name: name.to_owned(),
                description: description.to_owned(),
                variants: Vec::new(),
            }),
            "variant" => {
                if let Some((owner, variant_description)) = description.split_once(": ")
                    && let Some(layout) = layouts.iter_mut().find(|layout| layout.name == owner)
                {
                    layout.variants.push(VariantInfo {
                        name: name.to_owned(),
                        description: variant_description.trim().to_owned(),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(layouts)
}

pub fn find<'list>(
    known: &'list [LayoutInfo],
    reference: &LayoutRef<'_>,
) -> Result<&'list LayoutInfo, XkbError> {
    let info = known
        .iter()
        .find(|layout| layout.name == reference.layout)
        .ok_or_else(|| XkbError::UnknownLayout {
            layout: reference.layout.to_owned(),
        })?;
    if let Some(variant) = reference.variant
        && !info.variants.iter().any(|known| known.name == variant)
    {
        return Err(XkbError::UnknownVariant {
            layout: reference.layout.to_owned(),
            variant: variant.to_owned(),
        });
    }
    Ok(info)
}
