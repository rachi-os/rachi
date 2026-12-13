//! The secret a provider hands to the store, and the public facts about it.

use std::fmt;

use serde_json::Value;

/// A login as the provider stores it: opaque JSON the store seals. `Debug`
/// prints no content, so a token cannot reach a log through `{:?}`.
#[derive(Clone, PartialEq)]
pub struct Login(Value);

impl Login {
    pub fn new(value: Value) -> Self {
        Self(value)
    }

    /// The JSON. Handing it out is the caller's decision, never `Debug`'s.
    pub fn value(&self) -> &Value {
        &self.0
    }

    pub fn into_value(self) -> Value {
        self.0
    }
}

impl fmt::Debug for Login {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Login(..)")
    }
}

/// Public facts about a login. Empty text and `0` mean "not known".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    /// The provider's account id.
    pub uuid: String,
    pub email: String,
    pub display_name: String,
    pub org: String,
    /// Plan label such as `Max 20x` or `Pro`.
    pub plan: String,
    /// When the access token expires, in milliseconds since the epoch.
    pub expires_at: u64,
    /// When the refresh token expires, in milliseconds since the epoch.
    pub refresh_expires_at: u64,
}
