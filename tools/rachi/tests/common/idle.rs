//! The user unit that runs `swayidle`, read as text: its settings, its `swayidle` words and the
//! command that goes with each event. Nothing here starts `swayidle`.

use std::fs;
use std::path::PathBuf;

pub const UNIT: &str = "rachi-idle.service";

pub fn repository_file(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|cause| panic!("{}: {cause}", path.display()))
}

pub fn unit() -> String {
    repository_file(&format!("distributions/arch/packaging/lock/{UNIT}"))
}

/// Every value of `key=` outside comments.
pub fn setting(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix(&format!("{key}=")))
        .map(str::to_owned)
        .collect()
}

/// Words of an `ExecStart` line as systemd reads them: blanks separate, single quotes group.
pub fn words(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    for character in line.chars() {
        match character {
            '\'' => {
                quoted = !quoted;
                started = true;
            }
            blank if blank.is_whitespace() && !quoted => {
                if started {
                    found.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            other => {
                word.push(other);
                started = true;
            }
        }
    }
    assert!(!quoted, "unbalanced quote in {line}");
    if started {
        found.push(word);
    }
    found
}

pub fn exec_words() -> Vec<String> {
    let exec = setting(&unit(), "ExecStart");
    assert_eq!(exec.len(), 1, "one ExecStart");
    words(&exec[0])
}

/// The commands that follow `event` in the words of `swayidle` (the word after the event, or after its number).
pub fn commands_of(event: &str) -> Vec<String> {
    let all = exec_words();
    all.iter()
        .enumerate()
        .filter(|(_, word)| word.as_str() == event)
        .map(|(index, _)| all[index + 1].clone())
        .collect()
}
