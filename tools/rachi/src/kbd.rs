//! `rachi kbd list|preview`: the keyboard layouts the system's xkb data offers, and the keys of one
//! (for the keyboard preview of the hub). Read-only; the data comes from `SystemPaths::xkb_dir`.
//!
//! `layout_issues` is the check of `rachi config validate`: a layout the xkb data does not know.

use clap::Subcommand;
use rachi_agent::{AgentError, Report, output_schema};
use rachi_config::{Issue, Layer};
use rachi_input_core::InputConfig;
use rachi_xkb::{LayoutInfo, LayoutRef, Preview, XkbData, XkbError};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Environment;

const INPUT_FILE: &str = "input.toml";

#[derive(Subcommand)]
pub enum Command {
    /// List the keyboard layouts with their variants
    List,
    /// Print the keys of a layout: where each is and what it shows on every level
    Preview {
        /// The xkb layout name, for example `us`
        layout: String,
        /// The variant of the layout; by default the layout's own
        #[arg(long)]
        variant: Option<String>,
    },
}

/// What `rachi kbd list` prints.
#[derive(Serialize, JsonSchema)]
struct Listing {
    layouts: Vec<LayoutInfo>,
}

fn data(environment: &Environment) -> XkbData {
    XkbData::new(environment.system.xkb_dir())
}

fn refused(error: XkbError) -> AgentError {
    match &error {
        XkbError::Unreadable { .. } => AgentError::internal(error),
        XkbError::UnknownLayout { layout } => {
            let layout = layout.clone();
            AgentError::invalid_input(error.to_string()).detail("argument", layout)
        }
        XkbError::UnknownVariant { .. } => {
            AgentError::invalid_input(error.to_string()).detail("argument", "--variant")
        }
    }
}

fn listing_text(layouts: &[LayoutInfo]) -> String {
    layouts
        .iter()
        .flat_map(|layout| {
            let own = format!("{}\t{}", layout.name, layout.description);
            let variants = layout.variants.iter().map(|variant| {
                format!("{}({})\t{}", layout.name, variant.name, variant.description)
            });
            std::iter::once(own).chain(variants)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn preview_text(preview: &Preview) -> String {
    let mut rows: Vec<String> = Vec::new();
    for key in &preview.keys {
        let row = key.row as usize;
        if rows.len() <= row {
            rows.resize(row + 1, String::new());
        }
        let caps = if key.levels.is_empty() {
            "-".to_owned()
        } else {
            key.levels.join("/")
        };
        rows[row].push_str(&format!("{caps} "));
    }
    rows.iter()
        .map(|row| row.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let data = data(environment);
    match command {
        Command::List => {
            let layouts = data.list().map_err(refused)?;
            let text = listing_text(&layouts);
            Ok(Report::ok(printed(&Listing { layouts })?, text))
        }
        Command::Preview { layout, variant } => {
            let reference = LayoutRef {
                layout,
                variant: variant.as_deref(),
            };
            let preview = data.preview(&reference).map_err(refused)?;
            let text = preview_text(&preview);
            Ok(Report::ok(printed(&preview)?, text))
        }
    }
}

fn printed<Data: Serialize>(data: &Data) -> Result<Value, AgentError> {
    serde_json::to_value(data).map_err(AgentError::internal)
}

/// The layouts of `input.toml` that the xkb data does not know, one issue each. With no
/// `input.toml`, or no xkb data to judge by, there is nothing to say; an `input.toml` that does not
/// parse is for the owner of the file (`rachi-inputd`) to report.
pub fn layout_issues(environment: &Environment) -> Vec<Issue> {
    let Ok(text) = std::fs::read_to_string(environment.system.input_config()) else {
        return Vec::new();
    };
    let Ok(config) = InputConfig::parse(&text) else {
        return Vec::new();
    };
    let data = data(environment);
    if data.list().is_err() {
        return Vec::new();
    }
    let mut issues = Vec::new();
    for (index, keyboard) in config.keyboards.iter().enumerate() {
        for layout in &keyboard.layouts {
            let reference = LayoutRef {
                layout,
                variant: None,
            };
            if let Err(error) = data.check(&[reference]) {
                issues.push(Issue {
                    layer: Layer::System,
                    file: INPUT_FILE.to_owned(),
                    key: Some(format!("keyboard[{index}].layouts")),
                    message: error.to_string(),
                });
            }
        }
    }
    issues
}

pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "list": output_schema::<Listing>(),
            "preview": output_schema::<Preview>(),
        },
    }))
}
