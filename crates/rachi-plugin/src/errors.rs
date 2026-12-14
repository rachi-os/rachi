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
    summary: "The install failed and was rolled back; nothing of the plugin is left",
    details: &[
        DetailField::required("plugin", "The plugin id"),
        DetailField::required("step", "The step that failed"),
    ],
};

pub const ROLLBACK_FAILED: ErrorSpec = ErrorSpec {
    id: "plugin.install_rollback_failed",
    code: ExitCode::Failure,
    summary: "The install failed and the rollback did not finish; the journal is kept for recovery",
    details: &[
        DetailField::required("plugin", "The plugin id"),
        DetailField::required("reason", "What stopped the rollback"),
    ],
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

/// Every id of the plugin install, in the order they are published.
pub const ALL: &[ErrorSpec] = &[
    PATH_OUTSIDE_WHITELIST,
    SOURCE_INVALID,
    ALREADY_INSTALLED,
    INSTALL_FAILED,
    ROLLBACK_FAILED,
    NOT_INSTALLED,
    NOT_LOADABLE,
];
