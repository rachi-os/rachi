//! Opening the master key of ccswitch (`master.cred`).
//!
//! ccswitch seals the key with `systemd-creds` (TPM and host key), so only
//! root on the same machine can open it. Migration opens it once and keeps
//! the key's value (not the file) in agentctl's own key source.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

use rachi_agent::AgentError;
use zeroize::Zeroize;

use super::errors::{KEY_UNAVAILABLE, NO_SOURCE, PLAIN_KEY_REFUSED};
use crate::crypto::Key;

const PLAIN_MAGIC: &[u8] = b"PLAIN";
const CREDENTIAL_NAME: &str = "ccswitch";
const SYSTEMD_CREDS: &str = "/usr/bin/systemd-creds";
const SWITCH: &str = "AGENTCTL_INSECURE_PLAIN_KEY";

/// Something that turns ccswitch's `master.cred` into the key. A trait so that
/// tests never run `pkexec`.
pub trait CcswitchKeyOpener {
    fn open(&self, master_cred: &Path) -> Result<Key, AgentError>;
}

/// The opener of the command line: `pkexec systemd-creds decrypt`, or the
/// `PLAIN` test format of ccswitch when the environment allows it.
#[derive(Clone, Copy, Debug)]
pub struct CredOpener {
    allow_plain: bool,
}

impl CredOpener {
    /// Plain test keys are accepted only with `AGENTCTL_INSECURE_PLAIN_KEY=1`.
    pub fn from_env(env: &HashMap<String, String>) -> CredOpener {
        CredOpener {
            allow_plain: env.get(SWITCH).map(String::as_str) == Some("1"),
        }
    }
}

impl CcswitchKeyOpener for CredOpener {
    fn open(&self, master_cred: &Path) -> Result<Key, AgentError> {
        let content = fs::read(master_cred).map_err(|cause| {
            let spec = if cause.kind() == io::ErrorKind::NotFound {
                NO_SOURCE
            } else {
                KEY_UNAVAILABLE
            };
            AgentError::new(spec, format!("read master.cred: {cause}"))
        })?;
        match content.strip_prefix(PLAIN_MAGIC) {
            Some(plain) if self.allow_plain => Ok(Key::from_bytes(plain)?),
            Some(_) => Err(AgentError::new(
                PLAIN_KEY_REFUSED,
                "master.cred holds a plain test key; set AGENTCTL_INSECURE_PLAIN_KEY=1 to use it",
            )),
            None => decrypt_with_systemd_creds(master_cred),
        }
    }
}

fn decrypt_with_systemd_creds(master_cred: &Path) -> Result<Key, AgentError> {
    let mut output = Command::new("pkexec")
        .arg(SYSTEMD_CREDS)
        .arg("decrypt")
        .arg(format!("--name={CREDENTIAL_NAME}"))
        .arg(master_cred)
        .arg("-")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|cause| AgentError::new(KEY_UNAVAILABLE, format!("run pkexec: {cause}")))?;
    let key = if output.status.success() {
        Key::from_bytes(&output.stdout).map_err(AgentError::from)
    } else {
        Err(AgentError::new(
            KEY_UNAVAILABLE,
            "systemd-creds decrypt failed (cancelled or not the same machine)",
        ))
    };
    output.stdout.zeroize();
    key
}
