//! The real backend: a PAM transaction of the `rachi-lock` service for the user of the lock.
//!
//! All calls into libpam go through `nonstick`, which holds the `unsafe`; this crate has none.
//! The password reaches PAM only as the answer of the conversation, to the masked prompt.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt;

use nonstick::{
    AuthnFlags, BinaryData, ConversationAdapter, ErrorCode, Result, Transaction, TransactionBuilder,
};
use rachi_auth::{Backend, Zeroizing};

/// The PAM service of the lock; its file is `/etc/pam.d/rachi-lock`.
pub const SERVICE: &str = "rachi-lock";

/// Answers the one question PAM asks: the password. Anything else is refused.
struct PasswordConversation<'a> {
    password: &'a Zeroizing<Vec<u8>>,
}

impl ConversationAdapter for PasswordConversation<'_> {
    fn prompt(&self, _request: impl AsRef<OsStr>) -> Result<OsString> {
        Err(ErrorCode::ConversationError)
    }

    fn masked_prompt(&self, _request: impl AsRef<OsStr>) -> Result<OsString> {
        Ok(OsString::from_vec(self.password.to_vec()))
    }

    fn error_msg(&self, _message: impl AsRef<OsStr>) {}

    fn info_msg(&self, _message: impl AsRef<OsStr>) {}

    fn binary_prompt(&self, _data_and_type: (&[u8], u8)) -> Result<BinaryData> {
        Err(ErrorCode::ConversationError)
    }
}

/// Checks a password with PAM: `pam_authenticate`, then `pam_acct_mgmt`, for one user.
pub struct Pam {
    service: OsString,
    user: String,
}

impl Pam {
    pub fn new(service: impl Into<OsString>, user: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            user: user.into(),
        }
    }

    /// The `rachi-lock` service for `user`.
    pub fn lock_service(user: impl Into<String>) -> Self {
        Self::new(SERVICE, user)
    }

    fn run(&self, password: &Zeroizing<Vec<u8>>) -> Result<()> {
        let mut transaction = TransactionBuilder::new_with_service(&self.service)
            .username(&self.user)
            .build(PasswordConversation { password }.into_conversation())?;
        transaction.authenticate(AuthnFlags::empty())?;
        transaction.account_management(AuthnFlags::empty())
    }
}

impl Backend for Pam {
    fn check(&mut self, password: &Zeroizing<Vec<u8>>) -> bool {
        self.run(password).is_ok()
    }
}
