//! Who may connect to a socket.

/// The policy for the uid of a peer (`SO_PEERCRED`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Peers {
    /// Only [`Options::user`](crate::server::Options::user): the directory is 0700, the socket
    /// 0600. Every daemon that serves a user's session.
    #[default]
    Owner,
    /// Any local user: the directory is 0755, the socket 0666. Only for a service that has read
    /// topics and nothing a request could change, and whose state is not sensitive (a system
    /// daemon with `input.layout`). Writing is the service's own business: it must refuse it.
    AnyLocal,
}

impl Peers {
    /// Whether a peer of `peer` is served when the socket belongs to `owner`.
    pub fn admits(self, owner: u32, peer: u32) -> bool {
        match self {
            Self::Owner => owner == peer,
            Self::AnyLocal => true,
        }
    }

    pub(crate) fn directory_mode(self) -> u32 {
        match self {
            Self::Owner => 0o700,
            Self::AnyLocal => 0o755,
        }
    }

    pub(crate) fn socket_mode(self) -> u32 {
        match self {
            Self::Owner => 0o600,
            Self::AnyLocal => 0o666,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_is_the_default_and_refuses_another_uid() {
        assert_eq!(Peers::default(), Peers::Owner);
        assert!(Peers::Owner.admits(1000, 1000));
        assert!(!Peers::Owner.admits(1000, 1001));
        assert!(!Peers::Owner.admits(0, 1000));
    }

    #[test]
    fn any_local_admits_every_uid() {
        assert!(Peers::AnyLocal.admits(0, 1000));
        assert!(Peers::AnyLocal.admits(0, 0));
    }

    #[test]
    fn only_any_local_opens_the_modes() {
        assert_eq!(
            (Peers::Owner.directory_mode(), Peers::Owner.socket_mode()),
            (0o700, 0o600)
        );
        assert_eq!(
            (
                Peers::AnyLocal.directory_mode(),
                Peers::AnyLocal.socket_mode()
            ),
            (0o755, 0o666)
        );
    }
}
