//! Installed plugins and the shell they are held against, in the sandbox's home and root.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use rachi_plugin::receipt::{self, Receipt};

use super::Sandbox;

pub const SERVICE: &str = "service";
pub const BAR_WIDGET: &str = "bar-widget";

fn manifest(id: &str, kind: &str) -> String {
    format!(r#"{{"schemaVersion":1,"id":"{id}","version":"9.9.9","api":"1","kinds":["{kind}"]}}"#)
}

impl Sandbox {
    fn user_state(&self) -> PathBuf {
        self.home().join(".local/state/rachi")
    }

    pub fn user_plugin_dir(&self, id: &str) -> PathBuf {
        self.home().join(".local/share/rachi/plugins").join(id)
    }

    /// A directory with a manifest of one extension point and no receipt.
    pub fn plugin_directory(&self, id: &str, kind: &str) {
        let directory = self.user_plugin_dir(id);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("manifest.json"), manifest(id, kind)).unwrap();
        fs::write(directory.join("Widget.qml"), "Item {}\n").unwrap();
    }

    /// An installed user plugin: the directory and a receipt for version `version`.
    pub fn install_plugin(&self, id: &str, kind: &str, version: &str) {
        self.plugin_directory(id, kind);
        let receipt = Receipt::of_directory(
            id,
            version,
            &self.user_plugin_dir(id),
            vec![kind.to_owned()],
        )
        .unwrap();
        receipt::write(&self.user_state().join("plugins"), &receipt).unwrap();
    }

    /// An installed user plugin of kind `service` whose program prints `ran` (mode `mode`).
    pub fn install_service_plugin(&self, id: &str, exec: &str, mode: u32) {
        let directory = self.user_plugin_dir(id);
        fs::create_dir_all(directory.join("service")).unwrap();
        let manifest = format!(
            r#"{{"schemaVersion":1,"id":"{id}","version":"1.0.0","api":"1","kinds":["service"],"services":[{{"exec":"{exec}","unit":"user"}}]}}"#
        );
        fs::write(directory.join("manifest.json"), manifest).unwrap();
        let program = directory.join("service/run.sh");
        fs::write(&program, "#!/bin/sh\necho ran\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(mode)).unwrap();
        let receipt =
            Receipt::of_directory(id, "1.0.0", &directory, vec!["service".into()]).unwrap();
        receipt::write(self.plugin_receipt(id).parent().unwrap(), &receipt).unwrap();
    }

    pub fn plugin_receipt(&self, id: &str) -> PathBuf {
        receipt::path_of(&self.user_state().join("plugins"), id)
    }

    pub fn plugin_revision_file(&self) -> PathBuf {
        self.user_state().join("plugins/revision.json")
    }

    pub fn plugin_enabled_file(&self) -> PathBuf {
        self.user_state().join("plugins-enabled.json")
    }

    /// The directory a package of our repository lays plugin `id` in.
    pub fn package_dir(&self, id: &str) -> PathBuf {
        self.root().join("usr/share/rachi/plugin-packages").join(id)
    }

    /// A package of our repository holding plugin `id` at `version` with `body` as its QML; an
    /// earlier copy of the package is replaced.
    pub fn package_plugin(&self, id: &str, version: &str, body: &str) {
        let directory = self.package_dir(id);
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let text = format!(
            r#"{{"schemaVersion":1,"id":"{id}","version":"{version}","api":"1","kinds":["service"]}}"#
        );
        fs::write(directory.join("manifest.json"), text).unwrap();
        fs::write(directory.join("Widget.qml"), body).unwrap();
    }

    /// Replaces the `manifest.json` of a package.
    pub fn package_plugin_manifest(&self, id: &str, text: &str) {
        fs::write(self.package_dir(id).join("manifest.json"), text).unwrap();
    }

    /// Installs a package of `package_plugin` through the binary.
    pub fn install_package(&self, id: &str) {
        let source = self.package_dir(id);
        let output = self.rachi(&["plugin", "install", source.to_str().unwrap()]);
        assert!(output.status.success(), "{output:?}");
    }

    /// Updates to the package now in place.
    pub fn update_package(&self, id: &str) {
        let source = self.package_dir(id);
        let output = self.rachi(&["plugin", "update", source.to_str().unwrap()]);
        assert!(output.status.success(), "{output:?}");
    }

    /// An argument of a contract row: `@packages/<id>` and `@home/<path>` name places of the sandbox.
    pub fn resolve(&self, argument: &str) -> String {
        if let Some(id) = argument.strip_prefix("@packages/") {
            self.package_dir(id).display().to_string()
        } else if let Some(path) = argument.strip_prefix("@home/") {
            self.home().join(path).display().to_string()
        } else {
            argument.to_owned()
        }
    }

    /// An enabled shell module declaring `caps`.
    pub fn enabled_shell(&self, id: &str, caps: &[&str]) {
        self.put(
            &format!("usr/share/rachi/modules/shell/{id}.toml"),
            &format!("id = \"{id}\"\nkind = \"shell\"\ncontract = 1\ncaps = {caps:?}\n"),
        );
        self.put(
            "etc/rachi/modules.toml",
            &format!("schema = 1\nenabled = [\"shell.{id}\"]\n"),
        );
    }
}
