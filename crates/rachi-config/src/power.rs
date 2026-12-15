use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `power.toml` of the user: when the idle daemon locks, switches the screens off and suspends
/// (spec 19.1, row "Простой"). The user's own file in `~/.config/rachi`; it is not the system file
/// `/etc/rachi/power.toml` that 16.2 plans for `rachi-powerd`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Power {
    /// Used while the machine runs on mains.
    pub ac: IdleTimeouts,
    /// Used while the machine runs on its battery.
    pub battery: IdleTimeouts,
}

/// Seconds of idle time after which each thing happens; `0` means never. They count from the
/// start of the idle time, not from one another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct IdleTimeouts {
    /// Lock the session.
    pub lock_s: u32,
    /// Switch the screens off.
    pub screen_off_s: u32,
    /// Suspend the machine.
    pub sleep_s: u32,
}

impl Default for IdleTimeouts {
    fn default() -> Self {
        Self {
            lock_s: 300,
            screen_off_s: 330,
            sleep_s: 0,
        }
    }
}

impl crate::Config {
    /// The idle timeouts: the defaults under the user's layer.
    pub fn power(&self) -> Result<Power, rachi_agent::AgentError> {
        let located = crate::locate("power")?;
        let user = self.user_layer(located.spec)?;
        let known = crate::layers::known_only(&user, &located.defaults);
        crate::layers::merged(&located.defaults, &known)
            .try_into()
            .map_err(rachi_agent::AgentError::internal)
    }
}
