use rachi_agent::{AgentError, ExitCode};

/// Why a blob did not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptoError {
    /// Wrong key, wrong associated data or a changed blob: AES-GCM cannot tell
    /// these apart, and neither should the caller.
    BadKey,
    /// Not a blob at all: too short or an unknown magic.
    Corrupt,
}

impl std::fmt::Display for CryptoError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            CryptoError::BadKey => "wrong key or tampered file",
            CryptoError::Corrupt => "encrypted file has an unknown format",
        })
    }
}

impl std::error::Error for CryptoError {}

/// Error ids of the store.
pub mod errors {
    use super::ExitCode;
    use rachi_agent::ErrorSpec;

    pub const BAD_KEY: ErrorSpec = ErrorSpec {
        id: "store.bad_key",
        code: ExitCode::Failure,
        summary: "The key does not open the store, or an encrypted file was changed",
        details: &[],
    };

    pub const CORRUPT: ErrorSpec = ErrorSpec {
        id: "store.corrupt",
        code: ExitCode::Failure,
        summary: "An encrypted file has an unknown format",
        details: &[],
    };

    pub const ALL: &[ErrorSpec] = &[BAD_KEY, CORRUPT];
}

impl From<CryptoError> for AgentError {
    fn from(error: CryptoError) -> Self {
        let spec = match error {
            CryptoError::BadKey => errors::BAD_KEY,
            CryptoError::Corrupt => errors::CORRUPT,
        };
        AgentError::new(spec, error.to_string())
    }
}
