//! The PAM backend against real libpam, as far as a test can go without touching the host.
//!
//! Linux-PAM reads `/etc/pam.d` and `nonstick` has no way to point it at another directory
//! (`pam_start_confdir` is only in its raw bindings, which take `unsafe`), and a service name
//! given as a path is cut to its last component. So `correct_password_ok`, `wrong_password_no`
//! and `faillock_counts_wrong_attempts` run only in the VM (T47), against the installed
//! `/etc/pam.d/rachi-lock`. What runs here: libpam links, a transaction starts and ends, and a
//! service the host does not know (PAM then uses `other`, which denies) answers no to everything.
//! No password of a real account is ever checked.

use rachi_auth::{Backend, Zeroizing};
use rachi_lock_auth::pam::Pam;

fn password(text: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(text.as_bytes().to_vec())
}

#[test]
fn an_unknown_service_refuses_every_password() {
    let mut pam = Pam::new("rachi-test-no-such-service", "nobody-in-particular");
    assert!(!pam.check(&password("correct-horse")));
    assert!(!pam.check(&password("")));
}

#[test]
fn a_password_with_a_nul_byte_is_refused_not_a_panic() {
    let mut pam = Pam::new("rachi-test-no-such-service", "nobody-in-particular");
    assert!(!pam.check(&Zeroizing::new(b"pass\0word".to_vec())));
}
