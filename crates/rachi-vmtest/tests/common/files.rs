//! What is built from the working copy, put where a package would put it:
//! nothing of this is a package yet.

use std::path::{Path, PathBuf};

use rachi_vmtest::Agent;
use serde::Deserialize;

use super::{ask, required_path};

/// Where the files of the distribution go, kept by the distribution.
const FILES: &str = include_str!("../../../../distributions/arch/packaging/files.toml");

#[derive(Deserialize)]
struct Files {
    file: Vec<PlacedFile>,
}

#[derive(Deserialize)]
struct PlacedFile {
    from: String,
    to: String,
    mode: String,
}

fn distribution_file(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../distributions/arch")
        .join(relative)
}

pub fn put(agent: &mut Agent, from: &Path, to: &str, mode: u32) {
    let content = std::fs::read(from).unwrap_or_else(|cause| panic!("{}: {cause}", from.display()));
    let directory = Path::new(to).parent().expect("a path with a directory");
    ask(agent, &format!("mkdir -p {}", directory.display()));
    agent
        .write_file(to, &content, mode)
        .unwrap_or_else(|cause| panic!("{to}: {cause}"));
}

/// These programs of `VMTEST_PROGRAMS` and every file of the distribution.
pub fn place(agent: &mut Agent, programs: &[&str]) {
    let built = required_path("VMTEST_PROGRAMS");
    for program in programs {
        put(
            agent,
            &built.join(program),
            &format!("/usr/bin/{program}"),
            0o755,
        );
    }
    let files: Files = toml::from_str(FILES).expect("the list of the files is sound");
    for file in files.file {
        let mode = u32::from_str_radix(&file.mode, 8).expect("a mode in octal");
        put(agent, &distribution_file(&file.from), &file.to, mode);
    }
}
