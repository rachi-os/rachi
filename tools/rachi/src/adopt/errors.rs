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

/// The code 1: there is nothing to take back, the machine was never adopted
/// by this tool (or its records were removed).
pub const NO_RECORD: ErrorSpec = ErrorSpec {
    id: "adopt.no_record",
    code: ExitCode::Failure,
    summary: "No run of `rachi adopt` is recorded, so there is nothing to undo",
    details: &[],
};

/// The code 1: a reversal failed. The journal has a failed `undo` line and
/// the record is intact, so the undo can be run again.
pub const UNDO_FAILED: ErrorSpec = ErrorSpec {
    id: "adopt.undo_failed",
    code: ExitCode::Failure,
    summary: "The undo stopped; the record is intact and `rachi adopt --undo` can be run again",
    details: &[
        DetailField::required("record", "The directory of the run"),
        DetailField::optional("cause", "What stopped the undo"),
        DetailField::optional(
            "packages",
            "The packages the package manager refused to remove, when that is the cause",
        ),
    ],
};

/// The code 1: the undo ran and the machine is still not what the record
/// says it was. Not 5: that code is the snapshot boot (ADR-0031).
pub const UNDO_INCOMPLETE: ErrorSpec = ErrorSpec {
    id: "adopt.undo_incomplete",
    code: ExitCode::Failure,
    summary: "The undo finished but the machine differs from the record",
    details: &[
        DetailField::required("record", "The directory of the run"),
        DetailField::required("differences", "One line per package or file that differs"),
    ],
};

/// The code 6, as for the refusals of the plan: known, but not available
/// here, and retrying will not help. The way from the record stays.
pub const SNAPSHOT_UNDO_UNAVAILABLE: ErrorSpec = ErrorSpec {
    id: "adopt.snapshot_undo_unavailable",
    code: ExitCode::Unsupported,
    summary: "The undo cannot go back to the snapshot of this run; undo from the record",
    details: &[DetailField::required(
        "reason",
        "Why the snapshot cannot be used",
    )],
};

/// Every id of `rachi adopt`, in the order they are published.
pub const ALL: &[ErrorSpec] = &[
    NIXOS,
    CACHYOS_WAITS,
    UNSUPPORTED_DISTRIBUTION,
    ALREADY_RACHIOS,
    INTERRUPTED,
    STEP_FAILED,
    NO_RECORD,
    UNDO_FAILED,
    UNDO_INCOMPLETE,
    SNAPSHOT_UNDO_UNAVAILABLE,
];
