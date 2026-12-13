//! `agentctl init`: creates the store and its master key. Safe to run again: a store whose
//! key verifies is left alone, and a key is never overwritten.

use agentctl_core::crypto::{self, Key};
use agentctl_core::keys::key_source;
use agentctl_core::store::Store;
use rachi_agent::{AgentError, Report};
use serde_json::{Value, json};

use crate::context::Context;

/// Why an initialized store without a key is refused: the key cannot be guessed or remade.
fn key_is_missing() -> AgentError {
    AgentError::new(
        crypto::errors::BAD_KEY,
        "the store exists but the key source holds no key for it; restore the key (a new one would not open it)",
    )
}

/// A fresh store gets a fresh random key (or the key a half-done earlier `init` left in the
/// key source); an initialized store only has its key checked.
pub fn run(context: &Context) -> Result<Report<Value>, AgentError> {
    let store = Store::new(&context.paths.data_dir);
    let source = key_source(&context.environment, &context.paths);
    let stored = source.load()?;
    if store.initialized() {
        let key = stored.ok_or_else(key_is_missing)?;
        store.verify(&key)?;
        return Ok(outcome(false, "already initialized"));
    }
    let key = match stored {
        Some(key) => key,
        None => {
            let key = Key::generate();
            source.store(&key)?;
            key
        }
    };
    store.initialize(&key)?;
    Ok(outcome(
        true,
        "initialized: the store and its key are ready",
    ))
}

fn outcome(created: bool, text: &str) -> Report<Value> {
    Report::ok(json!({ "initialized": true, "created": created }), text)
}
