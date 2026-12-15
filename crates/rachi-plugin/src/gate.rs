//! The gate of the privileged side (05.4, ADR-0041): may this peer use this right?
//!
//! The allowlist is generated from the manifests of the installed plugins, never written by hand:
//! `ipc` items are topic patterns matched with `rachi_ipc::topics::matches`, `polkit` items are
//! action ids matched as declared. A peer that is not a plugin service is not gated. A peer whose
//! control group cannot be read is refused: the socket names the process that connected, and a
//! plugin service that lets a child connect and exit would otherwise be taken for no plugin.

use std::collections::BTreeMap;

use rachi_ipc::topics;

use crate::identity::{PluginIdentity, Resolver};
use crate::manifest::Manifest;

const IPC: &str = "ipc";
const POLKIT: &str = "polkit";

/// What a peer asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Right {
    /// A topic of `rachi-ipc`.
    Ipc(String),
    /// A polkit action id.
    Polkit(String),
}

impl Right {
    /// The name in `details.right` of the denial: `ipc:wm.window_action`.
    pub fn label(&self) -> String {
        match self {
            Self::Ipc(topic) => format!("{IPC}:{topic}"),
            Self::Polkit(action) => format!("{POLKIT}:{action}"),
        }
    }
}

/// The verdict for one request of one peer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Not a plugin service: the gate has no say.
    NotAPlugin,
    Allowed,
    Denied {
        plugin: String,
        right: Right,
    },
    /// The control group of the peer cannot be read (the process is gone): nobody can say that
    /// it is not a plugin, so it gets nothing.
    Unidentified {
        right: Right,
    },
}

/// The declared rights of every installed plugin, by plugin id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Allowlist {
    declared: BTreeMap<String, Declared>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Declared {
    ipc: Vec<String>,
    polkit: Vec<String>,
}

impl Allowlist {
    /// The allowlist of these manifests, and nothing else: its only source.
    pub fn from_manifests<'manifest>(
        manifests: impl IntoIterator<Item = &'manifest Manifest>,
    ) -> Self {
        let declared = manifests
            .into_iter()
            .map(|manifest| (manifest.id.clone(), Declared::of(manifest)))
            .collect();
        Self { declared }
    }

    /// Whether plugin `plugin` declared `right`. A plugin the list does not know declared nothing.
    pub fn allows(&self, plugin: &str, right: &Right) -> bool {
        let Some(declared) = self.declared.get(plugin) else {
            return false;
        };
        match right {
            Right::Ipc(topic) => declared
                .ipc
                .iter()
                .any(|pattern| topics::matches(pattern, topic)),
            Right::Polkit(action) => declared.polkit.iter().any(|item| item == action),
        }
    }
}

impl Declared {
    fn of(manifest: &Manifest) -> Self {
        let items = |right: &str| manifest.permissions.get(right).cloned().unwrap_or_default();
        Self {
            ipc: items(IPC),
            polkit: items(POLKIT),
        }
    }
}

/// The identity of the peer and the allowlist, together.
pub struct Gate<R: Resolver> {
    resolver: R,
    allowlist: Allowlist,
}

impl<R: Resolver> Gate<R> {
    pub fn new(resolver: R, allowlist: Allowlist) -> Self {
        Self {
            resolver,
            allowlist,
        }
    }

    /// Puts a newer allowlist in place; the identity part stays.
    pub fn replace_allowlist(&mut self, allowlist: Allowlist) {
        self.allowlist = allowlist;
    }

    /// The verdict for process `pid` asking for `right`.
    pub fn decide(&self, pid: u32, right: &Right) -> Decision {
        let Some(groups) = self.resolver.cgroup_of(pid) else {
            return Decision::Unidentified {
                right: right.clone(),
            };
        };
        let Some(PluginIdentity { id }) = PluginIdentity::of_groups(&groups) else {
            return Decision::NotAPlugin;
        };
        if self.allowlist.allows(&id, right) {
            Decision::Allowed
        } else {
            Decision::Denied {
                plugin: id,
                right: right.clone(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    struct Fake(HashMap<u32, String>);

    impl Resolver for Fake {
        fn cgroup_of(&self, pid: u32) -> Option<String> {
            self.0.get(&pid).cloned()
        }
    }

    fn manifest(id: &str, permissions: &str) -> Manifest {
        Manifest::parse(&format!(
            r#"{{"schemaVersion":1,"id":"{id}","version":"1.0.0","api":"1","kinds":[],"permissions":{permissions}}}"#
        ))
        .expect("manifest")
    }

    fn gate(permissions: &str) -> Gate<Fake> {
        let peers = HashMap::from([
            (10, "0::/app.slice/rachi-plugin@clock.service\n".to_owned()),
            (20, "0::/user.slice/session-1.scope\n".to_owned()),
        ]);
        let manifest = manifest("clock", permissions);
        Gate::new(Fake(peers), Allowlist::from_manifests([&manifest]))
    }

    fn topic(name: &str) -> Right {
        Right::Ipc(name.to_owned())
    }

    #[test]
    fn not_a_plugin_is_not_gated() {
        let gate = gate("{}");
        assert_eq!(gate.decide(20, &topic("wm.focus")), Decision::NotAPlugin);
    }

    /// A plugin service that lets a child connect and die leaves a peer nobody can look up.
    #[test]
    fn a_peer_whose_group_cannot_be_read_is_refused() {
        let gate = gate(r#"{"ipc":["wm.*"]}"#);
        let refused = Decision::Unidentified {
            right: topic("wm.focus"),
        };
        assert_eq!(gate.decide(99, &topic("wm.focus")), refused);
    }

    #[test]
    fn declared_topic_allowed() {
        let gate = gate(r#"{"ipc":["wm.focus","notify.*"],"polkit":["org.rachi.test.plugin"]}"#);
        assert_eq!(gate.decide(10, &topic("wm.focus")), Decision::Allowed);
        assert_eq!(gate.decide(10, &topic("notify.state")), Decision::Allowed);
        let action = Right::Polkit("org.rachi.test.plugin".into());
        assert_eq!(gate.decide(10, &action), Decision::Allowed);
    }

    #[test]
    fn undeclared_topic_denied() {
        let gate = gate(r#"{"ipc":["wm.focus"]}"#);
        let denied = Decision::Denied {
            plugin: "clock".into(),
            right: topic("wm.window_action"),
        };
        assert_eq!(gate.decide(10, &topic("wm.window_action")), denied);
        let action = Right::Polkit("org.rachi.test.plugin".into());
        assert!(matches!(gate.decide(10, &action), Decision::Denied { .. }));
        assert_eq!(topic("wm.window_action").label(), "ipc:wm.window_action");
    }

    #[test]
    fn allowlist_is_generated_not_written() {
        let narrow = manifest("clock", r#"{"ipc":["wm.focus"]}"#);
        let wide = manifest("clock", r#"{"ipc":["wm.*"]}"#);
        let other = manifest("other", r#"{"ipc":["wm.*"]}"#);
        let right = topic("wm.apply_layout");
        assert!(!Allowlist::from_manifests([&narrow]).allows("clock", &right));
        assert!(Allowlist::from_manifests([&wide]).allows("clock", &right));
        let both = Allowlist::from_manifests([&narrow, &other]);
        assert!(both.allows("other", &right));
        assert!(!both.allows("clock", &right));
        assert!(!both.allows("unknown", &right));
        assert_eq!(Allowlist::from_manifests([]), Allowlist::default());
    }
}
