//! The command line: `--list`, or a run with an optional `--fake <program>` and `--skip <case>`.

use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    List,
    Run(RunOptions),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RunOptions {
    /// The `rachi-fake-niri` program: run against the fake instead of the niri of `NIRI_SOCKET`.
    pub fake: Option<PathBuf>,
    /// Cases reported as skipped and not run.
    pub skip: Vec<String>,
}

pub const USAGE: &str =
    "usage: rachi-wm-contract [--list | [--fake <rachi-fake-niri>] [--skip <case>]...]";

pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut arguments = arguments.into_iter();
    let mut options = RunOptions::default();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--list" => return Ok(Command::List),
            "--fake" => options.fake = Some(PathBuf::from(value(&mut arguments, "--fake")?)),
            "--skip" => options.skip.push(value(&mut arguments, "--skip")?),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(Command::Run(options))
}

fn value(arguments: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    arguments
        .next()
        .ok_or_else(|| format!("{flag} needs a value"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(words: &[&str]) -> Result<Command, String> {
        parse(words.iter().map(|word| (*word).to_owned()))
    }

    #[test]
    fn list_fake_and_skip_are_read() {
        assert_eq!(parsed(&["--list"]), Ok(Command::List));
        assert_eq!(
            parsed(&["--fake", "fake-niri", "--skip", "one", "--skip", "two"]),
            Ok(Command::Run(RunOptions {
                fake: Some("fake-niri".into()),
                skip: vec!["one".into(), "two".into()],
            }))
        );
        assert_eq!(parsed(&[]), Ok(Command::Run(RunOptions::default())));
    }

    #[test]
    fn a_missing_value_and_an_unknown_flag_are_refused() {
        assert!(parsed(&["--fake"]).is_err());
        assert!(parsed(&["--nope"]).is_err());
    }
}
