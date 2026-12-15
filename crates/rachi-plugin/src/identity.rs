//! Who is the peer: a plugin service or not (05.4, ADR-0041).
//!
//! A plugin service runs as the user unit `rachi-plugin@<id>.service` (05.3); the control group of
//! the process names that unit, and the unit name is the plugin id. The group is read through a
//! [`Resolver`], so the gate can be tested with a fake and never trusts what a peer says about itself.

use std::fs;

use rachi_paths::SystemPaths;

const UNIT_PREFIX: &str = "rachi-plugin@";
const UNIT_SUFFIX: &str = ".service";

/// The plugin a process belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginIdentity {
    pub id: String,
}

/// Names the control-group path of a process, e.g. `/user.slice/.../rachi-plugin@clock.service`.
pub trait Resolver {
    /// `None` when the process is gone or its group cannot be read.
    fn cgroup_of(&self, pid: u32) -> Option<String>;
}

/// Reads the real `cgroup` file of a process, located through `rachi-paths`.
pub struct ProcResolver {
    paths: SystemPaths,
}

impl ProcResolver {
    pub fn new(paths: SystemPaths) -> Self {
        Self { paths }
    }
}

impl Resolver for ProcResolver {
    fn cgroup_of(&self, pid: u32) -> Option<String> {
        let text = fs::read_to_string(self.paths.process_cgroup_file(pid)).ok()?;
        Some(text)
    }
}

impl PluginIdentity {
    /// The plugin `pid` runs for, or `None` when it is not a plugin service.
    pub fn from_peer(resolver: &dyn Resolver, pid: u32) -> Option<Self> {
        Self::of_groups(&resolver.cgroup_of(pid)?)
    }

    /// The plugin the control groups in `text` (the `cgroup` file of a process) belong to.
    pub fn of_groups(text: &str) -> Option<Self> {
        text.lines()
            .filter_map(|line| line.rsplit(':').next())
            .flat_map(|path| path.split('/'))
            .find_map(plugin_id_of_unit)
            .map(|id| Self { id })
    }
}

/// A plugin service as its control group names it: the plugin, and the user whose service manager
/// runs the unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginUnit {
    pub id: String,
    /// The uid of `user@<uid>.service` above the unit; `None` when the unit is not under the
    /// service manager of a user.
    pub owner: Option<u32>,
}

impl PluginUnit {
    /// The plugin unit the control groups in `text` belong to, with the user above it.
    pub fn of_groups(text: &str) -> Option<Self> {
        text.lines()
            .filter_map(|line| line.rsplit(':').next())
            .find_map(Self::of_path)
    }

    fn of_path(path: &str) -> Option<Self> {
        let mut owner = None;
        for unit in path.split('/') {
            if let Some(id) = plugin_id_of_unit(unit) {
                return Some(Self { id, owner });
            }
            if let Some(uid) = uid_of_user_manager(unit) {
                owner = Some(uid);
            }
        }
        None
    }
}

/// `user@1000.service` is the service manager of uid 1000.
fn uid_of_user_manager(unit: &str) -> Option<u32> {
    let uid = unit.strip_prefix("user@")?.strip_suffix(UNIT_SUFFIX)?;
    let canonical = !uid.is_empty() && uid.bytes().all(|byte| byte.is_ascii_digit());
    canonical.then(|| uid.parse().ok()).flatten()
}

/// `rachi-plugin@clock.service` is the unit of plugin `clock`; any other name is not a plugin's.
pub fn plugin_id_of_unit(unit: &str) -> Option<String> {
    let id = unit.strip_prefix(UNIT_PREFIX)?.strip_suffix(UNIT_SUFFIX)?;
    (!id.is_empty()).then(|| id.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_name_to_plugin_id() {
        assert_eq!(
            plugin_id_of_unit("rachi-plugin@clock.service").as_deref(),
            Some("clock")
        );
        assert_eq!(plugin_id_of_unit("rachi-plugin@.service"), None);
        assert_eq!(plugin_id_of_unit("rachi-wmd.service"), None);
        assert_eq!(plugin_id_of_unit("rachi-plugin@clock.scope"), None);
        assert_eq!(plugin_id_of_unit("xrachi-plugin@clock.service"), None);
    }

    #[test]
    fn the_unit_names_the_user_above_it() {
        let own = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/rachi-plugin@clock.service\n";
        assert_eq!(
            PluginUnit::of_groups(own),
            Some(PluginUnit {
                id: "clock".into(),
                owner: Some(1000)
            })
        );
        let system = "0::/system.slice/rachi-plugin@clock.service\n";
        assert_eq!(
            PluginUnit::of_groups(system).and_then(|unit| unit.owner),
            None
        );
        // A manager named below the unit, or one that is not a number, names nobody.
        let below = "0::/app.slice/rachi-plugin@clock.service/user@0.service\n";
        assert_eq!(
            PluginUnit::of_groups(below).and_then(|unit| unit.owner),
            None
        );
        let signed = "0::/user@+0.service/rachi-plugin@clock.service\n";
        assert_eq!(
            PluginUnit::of_groups(signed).and_then(|unit| unit.owner),
            None
        );
        assert_eq!(
            PluginUnit::of_groups("0::/user.slice/session-1.scope\n"),
            None
        );
    }

    #[test]
    fn real_resolver_reads_the_cgroup_file_under_the_root() {
        let root = tempfile::tempdir().expect("temp dir");
        let paths = SystemPaths::new(root.path());
        let file = paths.process_cgroup_file(7);
        fs::create_dir_all(file.parent().expect("parent")).expect("proc dir");
        fs::write(
            &file,
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/rachi-plugin@clock.service\n",
        )
        .expect("write");
        let resolver = ProcResolver::new(paths);
        assert_eq!(
            PluginIdentity::from_peer(&resolver, 7),
            Some(PluginIdentity { id: "clock".into() })
        );
        assert_eq!(PluginIdentity::from_peer(&resolver, 8), None);
    }
}
