//! The step `write_install_toml`: the last one. Until it is written the
//! machine is not RachiOS, and a run that stopped earlier leaves no mark.

use rachi_host::Host;
use serde_json::{Value, json};

use crate::aside::missing_parents;
use crate::error::Result;
use crate::step_run::StepRun;

/// The schema of `install.toml`; the same as `install-model`'s
/// `SCHEMA_VERSION`. Not shared in code because `install-model` carries the
/// whole installer's answer file, and an adopted system answers nothing but
/// its mode.
const SCHEMA: u32 = 1;

/// Writes `/etc/rachi/install.toml` with `mode = "adopted"`. A file that is
/// already there is copied into the record first.
pub(crate) fn run(host: &mut dyn Host, run: &StepRun<'_>) -> Result<Value> {
    let path = run.paths.install_record();
    let name = path.to_string_lossy().into_owned();
    let kept = run.record.keep_extra(host, &name)?;
    let made = missing_parents(host, &path, None)?;
    run.progress(
        host,
        json!({ "written_file": {
            "path": name, "existed": kept.existed, "made_directories": made,
        } }),
    )?;
    let text = format!("schema = {SCHEMA}\nmode = \"adopted\"\n");
    host.write_atomic(&path, text.as_bytes(), 0o644)?;
    Ok(json!({ "path": name }))
}
