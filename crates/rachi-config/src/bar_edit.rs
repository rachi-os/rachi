//! Reading the bar as the user's layer gives it and appending an edit to it.

use rachi_agent::AgentError;
use toml::Value;

use crate::{Applied, Bar, Config, Edit, layers, locate};

const BAR_FILE: &str = "bar";

impl Bar {
    /// The edits of the main bar, or of `monitor`'s own override.
    pub fn edits_of(&self, monitor: Option<&str>) -> Vec<Edit> {
        match monitor {
            None => self.edits.clone(),
            Some(connector) => self
                .monitor
                .get(connector)
                .map(|own| own.edits.clone())
                .unwrap_or_default(),
        }
    }

    /// The bar with `edit` appended to the edits of `monitor` (`None`: the main bar).
    #[must_use]
    pub fn with_edit(&self, monitor: Option<&str>, edit: &Edit) -> Self {
        let mut edited = self.clone();
        let edits = match monitor {
            None => &mut edited.edits,
            Some(connector) => {
                &mut edited
                    .monitor
                    .entry(connector.to_owned())
                    .or_default()
                    .edits
            }
        };
        edits.push(edit.clone());
        edited
    }
}

impl Config {
    /// The bar: the defaults under the user's layer.
    pub fn bar(&self) -> Result<Bar, AgentError> {
        let located = locate(BAR_FILE)?;
        let user = self.user_layer(located.spec)?;
        let known = layers::known_only(&user, &located.defaults);
        layers::merged(&located.defaults, &known)
            .try_into()
            .map_err(AgentError::internal)
    }

    /// Where the user's layer of the bar is, written or not.
    pub fn bar_file(&self) -> Result<std::path::PathBuf, AgentError> {
        Ok(self.user_file(locate(BAR_FILE)?.spec))
    }

    /// Appends `edit` to the edits of the main bar, or of `monitor`'s own
    /// override, and writes the file back at once (or only says so under
    /// `dry_run`). The edits already there are kept in their order.
    pub fn push_bar_edit(
        &self,
        monitor: Option<&str>,
        edit: &Edit,
        dry_run: bool,
    ) -> Result<Applied, AgentError> {
        if monitor.is_some_and(|connector| connector.is_empty() || connector.contains('.')) {
            return Err(AgentError::invalid_input(
                "a monitor is named by its connector, such as `DP-1`",
            )
            .detail("argument", "monitor"));
        }
        let edits = self.bar()?.with_edit(monitor, edit).edits_of(monitor);
        let key = monitor.map_or_else(
            || format!("{BAR_FILE}.edits"),
            |connector| format!("{BAR_FILE}.monitor.{connector}.edits"),
        );
        let value = Value::try_from(edits).map_err(AgentError::internal)?;
        self.set(&key, &value.to_string(), dry_run)
    }
}
