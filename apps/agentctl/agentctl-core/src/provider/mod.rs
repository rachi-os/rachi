//! The `Provider` trait (10.2): what agentctl needs from an adapter. Core
//! knows no provider by name; each adapter lives in `agentctl-providers`.
//! Login with a UI, usage and token refresh join the trait with the adapters
//! that need them.

mod error;
mod login;

pub use error::{errors, not_signed_in, unreadable_file, unsupported};
pub use login::{Identity, Login};

use rachi_agent::AgentError;

/// What a provider can do; a caller asks before it calls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caps {
    /// Signs in through a flow agentctl can drive.
    pub login: bool,
    /// Reports usage and limits.
    pub usage: bool,
    /// Renews tokens itself.
    pub refresh: bool,
    /// Can make an account live by writing the provider's own files.
    pub activate_file: bool,
    /// Can make an account live through environment variables.
    pub activate_env: bool,
}

/// How an account is made live.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    /// Write the provider's own login files in place.
    File,
    /// Hand back environment variables for the next process to start.
    Env,
}

/// One provider of accounts.
pub trait Provider {
    /// Stable id: `claude-code`, `openrouter`, ... It is the account's
    /// provider part (`<provider>/<name>`) in the store.
    fn id(&self) -> &'static str;

    /// What this provider can do.
    fn caps(&self) -> Caps;

    /// The login the provider's own tool uses now; `None` when nobody is
    /// signed in. A damaged file is an error, never `None`.
    fn read_live(&self) -> Result<Option<Login>, AgentError>;

    /// Makes `login` the live account. An unsupported `how` is the error
    /// `module.unsupported`; nothing is written then.
    fn activate(&self, login: &Login, how: Activation) -> Result<(), AgentError>;

    /// Public facts about `login`, safe to keep unencrypted.
    fn identity(&self, login: &Login) -> Identity;
}
