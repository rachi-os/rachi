use rachi_auth::Backend;
use rachi_auth::Zeroizing;

/// The backend of a build without PAM: refuses every password. The PAM backend replaces it.
#[cfg(not(feature = "fake-backend"))]
struct Refusing;

#[cfg(not(feature = "fake-backend"))]
impl Backend for Refusing {
    fn check(&mut self, _password: &Zeroizing<Vec<u8>>) -> bool {
        false
    }
}

#[cfg(not(feature = "fake-backend"))]
pub fn chosen() -> impl Backend {
    Refusing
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
