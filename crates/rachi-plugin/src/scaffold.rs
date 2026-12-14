//! The tree `rachi plugin new <id>` writes (05.3): a plugin that passes `rachi plugin validate`
//! and `rachi plugin install` as it is, and the rules for the agent that writes the rest.

use serde_json::json;

use crate::install::check_id;

pub const UI_FILE: &str = "Widget.qml";
pub const SERVICE_FILE: &str = "service/run.sh";

/// One file of the scaffold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// Relative to the plugin directory, `/` separated.
    pub path: &'static str,
    pub content: String,
    pub executable: bool,
}

/// Every file of a new plugin `id`, or why `id` is not a plugin id.
pub fn files(id: &str) -> Result<Vec<File>, String> {
    check_id(id).map_err(|cause| cause.to_string())?;
    Ok(vec![
        file("manifest.json", manifest(id), false),
        file(UI_FILE, UI.to_owned(), false),
        file(SERVICE_FILE, SERVICE.to_owned(), true),
        file("README.md", readme(id), false),
        file("LICENSE", LICENSE.to_owned(), false),
        file("AGENTS.md", AGENTS.to_owned(), false),
    ])
}

fn file(path: &'static str, content: String, executable: bool) -> File {
    File {
        path,
        content,
        executable,
    }
}

fn manifest(id: &str) -> String {
    let value = json!({
        "schemaVersion": 1,
        "id": id,
        "version": "0.1.0",
        "api": "1",
        "kinds": ["bar-widget", "service"],
        "entryPoints": { "barWidget": UI_FILE },
        "barWidget": {
            "displayName": id,
            "category": "system",
            "allowMultiple": false,
            "defaultSection": "right",
            "priority": 50,
            "activity": "always"
        },
        "services": [{ "exec": SERVICE_FILE, "unit": "user" }]
    });
    let mut text = serde_json::to_string_pretty(&value).unwrap_or_default();
    text.push('\n');
    text
}

fn readme(id: &str) -> String {
    format!(
        "# {id}\n\nA plugin of the RachiOS shell: one bar widget (`{UI_FILE}`) and one user service \
         (`{SERVICE_FILE}`).\n\n```sh\nrachi plugin validate .\n```\n\nRules for whoever edits it are in \
         `AGENTS.md`.\n"
    )
}

const UI: &str = "import QtQuick\n\nItem {\n    implicitWidth: 24\n    implicitHeight: 24\n}\n";

const SERVICE: &str = "#!/bin/sh\nexec sleep infinity\n";

const LICENSE: &str = "SPDX-License-Identifier: MIT OR Apache-2.0\n\n\
Choose the licence of this plugin before it is published and put its full text here. Plugins of \
the RachiOS repository are MIT OR Apache-2.0, like the project.\n";

const AGENTS: &str = "# Rules for the agent that writes this plugin\n\n\
- Keep `manifest.json` valid: run `rachi plugin validate .` after every change to it.\n\
- Every right the plugin uses is declared in `permissions`; an undeclared right is denied. \
Rights declare what the plugin does; they do not isolate it (the sandbox comes after v1.0, ADR-0038).\n\
- The QML imports `QtQuick`, `QtQuick.Controls.Basic`, `QtQuick.Layouts` and nothing else; colours, \
sizes and text come from the `Theme` and `I18n` singletons, never literals.\n\
- No `Process`, no `XMLHttpRequest`, no loading of `file:` or `http:` URLs in QML. Whatever needs \
the system belongs in the service under `service/`.\n\
- A file is placed by its kind: QML and resources in this directory, services under `service/`. \
Nothing else is installed.\n\
- Do not enable the plugin from code: the user does, with `rachi plugin enable`.\n";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Manifest;
    use crate::validate::validate;

    #[test]
    fn the_scaffold_manifest_has_no_findings() {
        let list = files("a.clock").unwrap();
        let text = &list
            .iter()
            .find(|item| item.path == "manifest.json")
            .unwrap()
            .content;
        let manifest = Manifest::parse(text).unwrap();
        assert_eq!(validate(&manifest), []);
    }

    #[test]
    fn a_bad_id_gives_no_scaffold() {
        assert!(files("Bad Id").is_err());
        assert!(files(".hidden").is_err());
    }
}
