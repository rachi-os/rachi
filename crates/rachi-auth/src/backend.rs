use zeroize::Zeroizing;

/// What decides whether a password is right: PAM in the real child, a fake in tests.
pub trait Backend {
    /// `true` only when the password is accepted. Any failure of the check is `false`.
    fn check(&mut self, password: &Zeroizing<Vec<u8>>) -> bool;
}
