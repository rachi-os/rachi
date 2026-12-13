//! `layouts.toml`: the default mode and the per-workspace rows. The one
//! parser of the file; `bridge::config` reads the default mode through it.

use rachi_agent::AgentError;
use rachi_caps::{CapSet, wm};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::compositor::Result;
use crate::model::{LayoutMode, TilingVariant};

/// The mode of a workspace that `layouts.toml` does not name.
pub const DEFAULT_MODE: LayoutMode = LayoutMode::Scrolling;

/// One `[[workspace]]` row: selected by `name`, `index` and/or `output`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceLayout {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    pub mode: LayoutMode,
    /// The share of the master, strictly between 0 and 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_ratio: Option<f64>,
    /// `dwindle` needs the cap `layout.dwindle`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<TilingVariant>,
}

/// The whole file. An empty file is valid and means the defaults.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayoutsToml {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<LayoutMode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspace: Vec<WorkspaceLayout>,
}

impl LayoutsToml {
    /// Reads the text; a malformed value or an unknown mode is `input.invalid`.
    pub fn parse(text: &str) -> Result<Self> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        toml::from_str(text)
            .map_err(|cause| AgentError::invalid_input(format!("layouts.toml: {cause}")))
    }

    /// Reads the text and checks it against the capabilities of the
    /// compositor: a bad ratio or a row without a selector is `input.invalid`,
    /// a variant the compositor lacks is code 6.
    pub fn parse_valid(text: &str, caps: &CapSet, module: &str) -> Result<Self> {
        let parsed = Self::parse_checked(text)?;
        for row in &parsed.workspace {
            row.require_caps(caps, module)?;
        }
        Ok(parsed)
    }

    /// Reads the text and checks what holds for any compositor: the rows and
    /// their ratios. What needs a capability is left to [`Self::parse_valid`].
    pub fn parse_checked(text: &str) -> Result<Self> {
        let parsed = Self::parse(text)?;
        for row in &parsed.workspace {
            row.check()?;
        }
        Ok(parsed)
    }

    pub fn default_mode(&self) -> LayoutMode {
        self.default.unwrap_or(DEFAULT_MODE)
    }
}

impl WorkspaceLayout {
    fn check(&self) -> Result<()> {
        if self.name.is_none() && self.index.is_none() && self.output.is_none() {
            return Err(AgentError::invalid_input(
                "layouts.toml: a [[workspace]] row needs a name, an index or an output",
            ));
        }
        if let Some(ratio) = self.master_ratio
            && !(ratio > 0.0 && ratio < 1.0)
        {
            return Err(AgentError::invalid_input(format!(
                "layouts.toml: master_ratio = {ratio} is not between 0 and 1"
            )));
        }
        Ok(())
    }

    fn require_caps(&self, caps: &CapSet, module: &str) -> Result<()> {
        if self.variant == Some(TilingVariant::Dwindle) {
            caps.require(wm::LAYOUT_DWINDLE, module)?;
        }
        Ok(())
    }
}
