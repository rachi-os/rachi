//! The step `enable_boot_counter`: the counter file on the boot partition and
//! the three units that confirm or disarm a start (ADR-0039).

use std::path::Path;

use rachi_boot::counter::{DIRECTORY, TRIES, file_name};
use rachi_host::Host;
use rachi_snapboot_core::counting;
use serde_json::Value;

use super::journal_new_file;
use crate::error::Result;
use crate::step_run::StepRun;
use crate::step_services;

const UNITS: [&str; 3] = [
    "rachi-boot-check.service",
    "rachi-boot-bless.service",
    "rachi-boot-disarm.service",
];

pub(crate) fn run(host: &mut dyn Host, run: &StepRun<'_>, esp: &Path) -> Result<Value> {
    let directory = esp.join(DIRECTORY);
    let counted = host
        .list(&directory)?
        .is_some_and(|names| !names.is_empty());
    if !counted {
        journal_new_file(host, run, &directory.join(file_name(TRIES)), Some(esp))?;
        counting::confirm(host, esp)?;
    }
    let units: Vec<String> = UNITS.iter().map(|unit| (*unit).to_owned()).collect();
    step_services::run(host, run, &units)
}
