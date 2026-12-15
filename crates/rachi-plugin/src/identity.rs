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
