use rachi_auth::Backend;
use rachi_auth::Zeroizing;

#[cfg(not(feature = "fake-backend"))]
use rachi_lock_auth::{account::current_user, pam::Pam};

/// The backend of a build without a user to ask PAM about: refuses every password.
#[cfg(not(feature = "fake-backend"))]
struct Refusing;

#[cfg(not(feature = "fake-backend"))]
impl Backend for Refusing {
    fn check(&mut self, _password: &Zeroizing<Vec<u8>>) -> bool {
        false
    }
}

/// The release backend: PAM for the user who runs the lock; no user known means no answer but no.
#[cfg(not(feature = "fake-backend"))]
enum Release {
    Pam(Pam),
    Refusing(Refusing),
}

#[cfg(not(feature = "fake-backend"))]
impl Backend for Release {
    fn check(&mut self, password: &Zeroizing<Vec<u8>>) -> bool {
        match self {
            Self::Pam(pam) => pam.check(password),
            Self::Refusing(refusing) => refusing.check(password),
        }
    }
}

#[cfg(not(feature = "fake-backend"))]
pub fn chosen() -> impl Backend {
    match current_user() {
        Some(user) => Release::Pam(Pam::lock_service(user)),
        None => Release::Refusing(Refusing),
    }
}

/// Accepts `correct-horse`; a password that starts with `hang` never gets an answer.
#[cfg(feature = "fake-backend")]
struct Fake;

#[cfg(feature = "fake-backend")]
impl Backend for Fake {
    fn check(&mut self, password: &Zeroizing<Vec<u8>>) -> bool {
        if password.starts_with(b"hang") {
            loop {
                std::thread::park();
            }
        }
        password.as_slice() == b"correct-horse"
    }
}

#[cfg(feature = "fake-backend")]
pub fn chosen() -> impl Backend {
    Fake
}
