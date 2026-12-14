//! The names on `lock.sock`.

/// The service, as in the name of its socket.
pub const SERVICE: &str = "lock";
/// Request: the state now, `{"locked": bool}`.
pub const STATE: &str = "lock.state";
/// Event (state first on subscribe): the same document, sent when it changes.
pub const EVENT: &str = "lock.event";
/// Every topic of the service.
pub const ALL: [&str; 2] = [STATE, EVENT];

/// The user unit that runs the lock; `rachi lock` starts it, the bridge stops it after an unlock.
pub const UNIT: &str = "rachi-lock.service";
