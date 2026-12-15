//! The error ids `plugin.*` of the install (05.3). A binary adds [`ALL`] to its catalogue.
//! Ids are added and never renamed.

use rachi_agent::{DetailField, ErrorSpec, ExitCode};

pub const PATH_OUTSIDE_WHITELIST: ErrorSpec = ErrorSpec {
    id: "plugin.path_outside_whitelist",
    code: ExitCode::InvalidInput,
    summary: "A file of the plugin has a path or a kind the install does not place; nothing was written",
    details: &[
        DetailField::required("path", "The path, as the source or the manifest names it"),
        DetailField::required(
            "reason",
            "absolute, parent_component, symlink, not_regular or unknown_kind",
        ),
    ],
};

pub const SOURCE_INVALID: ErrorSpec = ErrorSpec {
    id: "plugin.source_invalid",
    code: ExitCode::InvalidInput,
    summary: "The source directory is not an installable plugin; nothing was written",
    details: &[DetailField::required("reason", "What is wrong with it")],
};

pub const ALREADY_INSTALLED: ErrorSpec = ErrorSpec {
    id: "plugin.already_installed",
    code: ExitCode::Failure,
    summary: "A directory or a receipt of this plugin id is already there; nothing was changed",
    details: &[DetailField::required("plugin", "The plugin id")],
};

pub const INSTALL_FAILED: ErrorSpec = ErrorSpec {
    id: "plugin.install_failed",
    code: ExitCode::Failure,
    summary: "An install, update, rollback or uninstall failed and was rolled back; the plugin is as it was",
    details: &[
        DetailField::required("plugin", "The plugin id"),
        DetailField::required("step", "The step that failed"),
    ],
};

pub const ROLLBACK_FAILED: ErrorSpec = ErrorSpec {
    id: "plugin.install_rollback_failed",
    code: ExitCode::Failure,
    summary: "A step failed and so did its rollback; for an install the journal is kept for recovery",
    details: &[
        DetailField::required("plugin", "The plugin id"),
        DetailField::required("reason", "What stopped the rollback"),
    ],
};

pub const SOURCE_FOREIGN: ErrorSpec = ErrorSpec {
    id: "plugin.source_foreign",
    code: ExitCode::InvalidInput,
    summary: "The source is not a package of our repository (ADR-0038: third-party plugins and catalogs come after v1.0); nothing was written",
    details: &[
        DetailField::required("source", "The source as given"),
        DetailField::required(
            "allowed",
            "The directory the packages of our repository lay plugins in",
        ),
    ],
};

pub const MANIFEST_INVALID: ErrorSpec = ErrorSpec {
    id: "plugin.manifest_invalid",
    code: ExitCode::ProblemsFound,
    summary: "The manifest of the source has findings of `rachi plugin validate`; nothing was written",
    details: &[DetailField::required(
        "findings",
        "The findings, each `{id, evidence}`, as `rachi plugin validate` prints them",
    )],
};

pub const QML_INVALID: ErrorSpec = ErrorSpec {
    id: "plugin.qml_invalid",
    code: ExitCode::ProblemsFound,
    summary: "The QML or JavaScript of the plugin has findings of `rachi plugin validate`; nothing was changed",
    details: &[DetailField::required(
        "findings",
        "The findings, each `{id, evidence}`, as `rachi plugin validate` prints them",
    )],
};

pub const NO_PREVIOUS: ErrorSpec = ErrorSpec {
    id: "plugin.no_previous",
    code: ExitCode::Failure,
    summary: "There is no earlier version kept to roll back to (it is kept from one update to the next)",
    details: &[DetailField::required("plugin", "The plugin id")],
};

pub const UNLISTED_FILES: ErrorSpec = ErrorSpec {
    id: "plugin.has_unlisted_files",
    code: ExitCode::Failure,
    summary: "The plugin directory holds files its receipt does not list; uninstall removes only listed files and so refuses",
    details: &[
        DetailField::required("plugin", "The plugin id"),
        DetailField::required(
            "files",
            "The unlisted files, relative to the plugin directory",
        ),
    ],
};

pub const TARGET_NOT_EMPTY: ErrorSpec = ErrorSpec {
    id: "plugin.target_not_empty",
    code: ExitCode::InvalidInput,
    summary: "`rachi plugin new` will not write into a directory that has files in it; nothing was written",
    details: &[DetailField::required("path", "The target directory")],
};

pub const NOT_INSTALLED: ErrorSpec = ErrorSpec {
    id: "plugin.not_installed",
    code: ExitCode::InvalidInput,
    summary: "No plugin of this id is installed",
    details: &[DetailField::required("plugin", "The plugin id")],
};

pub const NOT_LOADABLE: ErrorSpec = ErrorSpec {
    id: "plugin.not_loadable",
    code: ExitCode::Failure,
    summary: "The plugin is installed but cannot be loaded (no receipt, or files that differ from it); it was not enabled",
    details: &[
        DetailField::required("plugin", "The plugin id"),
        DetailField::required(
            "findings",
            "The ids of the findings, from `rachi plugin validate --installed`",
        ),
    ],
};

pub const RECOVERY_PENDING: ErrorSpec = ErrorSpec {
    id: "plugin.recovery_pending",
    code: ExitCode::Failure,
    summary: "An earlier update, rollback or uninstall of this plugin was interrupted and left its journal; it must be recovered before another change",
    details: &[DetailField::required("plugin", "The plugin id")],
};

pub const DOWNGRADE_REFUSED: ErrorSpec = ErrorSpec {
    id: "plugin.downgrade_refused",
    code: ExitCode::InvalidInput,
    summary: "The source has an older version than the installed one; `rachi plugin update --allow-downgrade` takes it; nothing was written",
    details: &[
        DetailField::required("plugin", "The plugin id"),
        DetailField::required("installed", "The installed version"),
        DetailField::required("offered", "The version of the source"),
    ],
};

pub const SERVICE_REFUSED: ErrorSpec = ErrorSpec {
    id: "plugin.service_refused",
    code: ExitCode::InvalidInput,
    summary: "The service of the plugin cannot be run: its program is not a vouched, executable file under the plugin's service/ directory, or the plugin is not enabled; nothing was started or recorded",
    details: &[
        DetailField::required("plugin", "The plugin id"),
        DetailField::required("reason", "What is wrong with the service"),
    ],
};

pub const SERVICE_FAILED: ErrorSpec = ErrorSpec {
    id: "plugin.service_failed",
    code: ExitCode::Failure,
    summary: "The user manager did not start or stop the unit of the plugin's service",
    details: &[
        DetailField::required("plugin", "The plugin id"),
        DetailField::required("unit", "The unit, `rachi-plugin@<id>.service`"),
        DetailField::required("reason", "What systemctl said"),
    ],
};

/// Every id of the plugin install, in the order they are published.
pub const ALL: &[ErrorSpec] = &[
    PATH_OUTSIDE_WHITELIST,
    SOURCE_INVALID,
    ALREADY_INSTALLED,
    INSTALL_FAILED,
    ROLLBACK_FAILED,
    SOURCE_FOREIGN,
    MANIFEST_INVALID,
    QML_INVALID,
    NO_PREVIOUS,
    UNLISTED_FILES,
    TARGET_NOT_EMPTY,
    NOT_INSTALLED,
    NOT_LOADABLE,
    RECOVERY_PENDING,
    DOWNGRADE_REFUSED,
    SERVICE_REFUSED,
    SERVICE_FAILED,
];
