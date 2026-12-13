//! The error ids `adopt.*` of `rachi adopt`.
//!
//! A refusal of the plan keeps the id `adopt-plan` gave it; this file only
//! says which exit code each id has and what its `details` hold. The test
//! catalogue includes this file by path, so there is one home for the ids.
//! Ids are added and never renamed.

use rachi_agent::{DetailField, ErrorSpec, ExitCode};

const REASON: DetailField = DetailField::required(
    "reason",
    "Why this machine is not adopted, in words for a person",
);

/// The code 6 says "known, but not available here, retrying will not help"
/// (ADR-0031): a system that cannot be adopted is exactly that. The code 2
/// would blame the input, and the person asked for nothing wrong.
pub const NIXOS: ErrorSpec = ErrorSpec {
    id: "adopt.nixos",
    code: ExitCode::Unsupported,
    summary: "NixOS is declarative and is not converted in place",
    details: &[REASON],
};

pub const CACHYOS_WAITS: ErrorSpec = ErrorSpec {
    id: "adopt.cachyos_waits",
    code: ExitCode::Unsupported,
    summary: "CachyOS waits for the answer on the order of the repositories",
    details: &[REASON],
};

pub const UNSUPPORTED_DISTRIBUTION: ErrorSpec = ErrorSpec {
    id: "adopt.unsupported_distribution",
    code: ExitCode::Unsupported,
    summary: "The distribution is not Arch and has no adopt of its own",
    details: &[REASON],
};

/// The code 1: the machine is in a state the command cannot start from (as
/// `tx.busy` is), not a value the caller got wrong and not a lack of a feature.
pub const ALREADY_RACHIOS: ErrorSpec = ErrorSpec {
    id: "adopt.already_rachios",
    code: ExitCode::Failure,
    summary: "The machine already carries the install record of RachiOS",
    details: &[REASON],
};

/// The code 1, as for `already_rachios`: an earlier run left the machine
/// half changed, which is a state the command cannot start from. Not 5:
/// that code is "booted from a snapshot" (ADR-0031).
pub const INTERRUPTED: ErrorSpec = ErrorSpec {
    id: "adopt.interrupted",
    code: ExitCode::Failure,
    summary: "An earlier run did not finish; take it back with `rachi adopt --undo` first",
    details: &[DetailField::required(
        "record",
        "The directory of the run that did not finish",
    )],
};

/// The code 1: the command ran and a step of it failed. The journal of the
/// record has a `failed` line for the step, and `--undo` takes the run back.
pub const STEP_FAILED: ErrorSpec = ErrorSpec {
    id: "adopt.step_failed",
    code: ExitCode::Failure,
    summary: "A step of the apply failed; the record is kept for `rachi adopt --undo`",
    details: &[
        DetailField::required("step", "The journal name of the step that failed"),
        DetailField::required("record", "The directory of the run"),
        DetailField::optional("cause", "What stopped the step"),
    ],
};

/// Like `module.deferred`: the undo is not there yet.
pub const NOT_READY: ErrorSpec = ErrorSpec {
    id: "adopt.not_ready",
    code: ExitCode::Unsupported,
    summary: "The undo is not available yet",
    details: &[DetailField::required("action", "`undo`: what was asked")],
};

/// Every id of `rachi adopt`, in the order they are published.
pub const ALL: &[ErrorSpec] = &[
    NIXOS,
    CACHYOS_WAITS,
    UNSUPPORTED_DISTRIBUTION,
    ALREADY_RACHIOS,
    INTERRUPTED,
    STEP_FAILED,
    NOT_READY,
];
