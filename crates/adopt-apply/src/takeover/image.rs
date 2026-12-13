//! The steps `build_uki` and `write_last_good_entry`: the two unified images
//! of the running kernel, built by the code the installed system renews them
//! with.

use std::path::Path;

use rachi_boot::{BootLayout, BootScheme};
use rachi_host::Host;
use rachi_snapboot_core::last_image::{self, Kernel, RECORD_FILE, Renewed, SIDE_FILE_SUFFIX};
use serde_json::{Value, json};

use super::{failure, journal_new_file, refuse_taken};
use crate::error::Result;
use crate::step_run::StepRun;

fn image_of(layout: &BootLayout) -> &str {
    layout.image.uki().unwrap_or_default()
}

pub(crate) fn build_uki(host: &mut dyn Host, run: &StepRun<'_>, esp: &Path) -> Result<Value> {
    let layout = BootLayout::of(BootScheme::Uefi);
    let image = esp.join(image_of(&layout));
    refuse_taken(host, &image)?;
    journal_new_file(host, run, &image, Some(esp))?;
    journal_new_file(host, run, &side_of(&image), None)?;
    make_parent(host, &image)?;
    last_image::build_usual(host, run.paths, Kernel::Running, &layout, esp)?;
    Ok(json!({ "image": image }))
}

pub(crate) fn write_last_good_entry(
    host: &mut dyn Host,
    run: &StepRun<'_>,
    esp: &Path,
) -> Result<Value> {
    let layout = BootLayout::of(BootScheme::Uefi);
    let image = esp.join(image_of(&layout.last_good()));
    let record = esp.join(RECORD_FILE);
    refuse_taken(host, &image)?;
    refuse_taken(host, &record)?;
    journal_new_file(host, run, &image, Some(esp))?;
    journal_new_file(host, run, &side_of(&image), None)?;
    journal_new_file(host, run, &record, None)?;
    make_parent(host, &image)?;
    match last_image::renew_on(host, run.paths, Kernel::Running, &layout, esp)? {
        Renewed::Yes | Renewed::NotNeeded => Ok(json!({ "image": image })),
        Renewed::KernelReplaced => Err(failure(
            "make the last good image",
            "the kernel files on the disk are not the ones that run",
        )),
    }
}

/// `ukify` writes the image itself and does not make its directory; the
/// journal line before has recorded which directories are new.
fn make_parent(host: &mut dyn Host, image: &Path) -> Result<()> {
    if let Some(parent) = image.parent() {
        host.create_dir(parent)?;
    }
    Ok(())
}

fn side_of(image: &Path) -> std::path::PathBuf {
    format!("{}{SIDE_FILE_SUFFIX}", image.display()).into()
}
