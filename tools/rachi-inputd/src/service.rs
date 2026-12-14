//! The D-Bus interface `dev.rachios.Input1` on the system bus: the only way to change the rules or
//! the consent (19.2). Both changes ask polkit for `org.rachi.input.configure` about the caller's
//! bus name before anything is written; a refusal is `auth.required` (code 3).

use std::sync::Arc;

use rachi_agent::AgentError;
use rachi_dbus::error::BusError;
use rachi_dbus::polkit::{Authority, Question};
use zbus::message::Header;

use crate::settings::Settings;

pub const BUS_NAME: &str = "dev.rachios.Input1";
pub const OBJECT_PATH: &str = "/dev/rachios/Input1";
pub const ACTION: &str = "org.rachi.input.configure";

pub struct Configurator<Asked> {
    authority: Asked,
    settings: Arc<Settings>,
}

impl<Asked: Authority> Configurator<Asked> {
    pub fn new(authority: Asked, settings: Arc<Settings>) -> Self {
        Self {
            authority,
            settings,
        }
    }

    async fn allow(&self, header: &Header<'_>, what: &str) -> Result<(), AgentError> {
        let caller = header
            .sender()
            .map(ToString::to_string)
            .ok_or_else(|| AgentError::internal("the call came over a connection without a bus"))?;
        let question = Question::new(caller, ACTION, true).detail("operation", what);
        self.authority.check(&question).await?.into_result(ACTION)
    }
}

#[zbus::interface(name = "dev.rachios.Input1")]
impl<Asked: Authority + Send + Sync + 'static> Configurator<Asked> {
    /// Replaces `input.toml` with `text` when it is valid.
    async fn configure(
        &self,
        text: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), BusError> {
        self.allow(&header, "change the keyboard layouts").await?;
        Ok(self.settings.replace_config(&text)?)
    }

    /// Gives or withdraws the consent to read keys.
    async fn set_consent(
        &self,
        granted: bool,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), BusError> {
        let what = if granted {
            "allow reading the keyboard"
        } else {
            "stop reading the keyboard"
        };
        self.allow(&header, what).await?;
        Ok(self.settings.set_consent(granted)?)
    }

    /// The text of `input.toml` now in use.
    async fn get_config(&self) -> String {
        self.settings.config_text()
    }

    async fn get_consent(&self) -> bool {
        self.settings.snapshot().consent
    }
}
