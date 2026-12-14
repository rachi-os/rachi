//! Installed plugins and the shell they are held against, in the sandbox's home and root.

use std::fs;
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

    pub fn plugin_receipt(&self, id: &str) -> PathBuf {
        receipt::path_of(&self.user_state().join("plugins"), id)
    }

    pub fn plugin_revision_file(&self) -> PathBuf {
        self.user_state().join("plugins/revision.json")
    }

    pub fn plugin_enabled_file(&self) -> PathBuf {
        self.user_state().join("plugins-enabled.json")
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
