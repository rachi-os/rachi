//! Error ids of the daemon and of its client; they live here so the command line and the
//! contract tests list them with the others.

pub mod errors {

    use rachi_agent::{DetailField, ErrorSpec, ExitCode};

    pub const NOT_RUNNING: ErrorSpec = ErrorSpec {
        id: "daemon.not_running",
        code: ExitCode::Failure,
        summary: "No daemon answers on its socket",
        details: &[DetailField::required("socket", "The socket that was asked")],
    };

    pub const ALREADY_RUNNING: ErrorSpec = ErrorSpec {
        id: "daemon.already_running",
        code: ExitCode::Failure,
        summary: "Another daemon already answers on the socket",
        details: &[],
    };

    pub const STEP_FAILED: ErrorSpec = ErrorSpec {
        id: "daemon.step_failed",
        code: ExitCode::Failure,
        summary: "A step of a plan failed; the steps after it were not run",
        details: &[],
    };

    pub const ALL: &[ErrorSpec] = &[NOT_RUNNING, ALREADY_RUNNING, STEP_FAILED];
}
