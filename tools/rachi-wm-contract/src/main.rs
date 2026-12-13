//! `rachi-wm-contract`: the cases of `rachi_wm::contract` against niri through
//! the bridge. Test-only: it is in no package and no image (the VM test copies it).
//!
//! Without arguments it runs on the niri of `$NIRI_SOCKET` with windows made by
//! `alacritty`; `--fake <rachi-fake-niri>` runs on the fake niri process instead.
//! It prints one JSON object per case and exits 0 when no case failed, else 1.

mod args;
mod fake;
mod opened;
mod real;
mod report;

use std::process::ExitCode;

use rachi_wm::contract::{CASES, Fixture};

use args::{Command, RunOptions, USAGE};
use report::{Outcome, any_failed};

fn main() -> ExitCode {
    match args::parse(std::env::args().skip(1)) {
        Ok(Command::List) => {
            for (name, _) in CASES {
                println!("{name}");
            }
            ExitCode::SUCCESS
        }
        Ok(Command::Run(options)) => match run(&options) {
            Ok(outcomes) => finish(&outcomes),
            Err(message) => {
                eprintln!("rachi-wm-contract: {message}");
                ExitCode::from(1)
            }
        },
        Err(message) => {
            eprintln!("rachi-wm-contract: {message}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run(options: &RunOptions) -> Result<Vec<Outcome>, String> {
    let fixture: Box<dyn Fixture> = match &options.fake {
        Some(program) => Box::new(fake::FakeProcessFixture::start(program)?),
        None => Box::new(real::RealNiriFixture::start().map_err(|cause| cause.to_string())?),
    };
    Ok(report::run(fixture.as_ref(), &options.skip))
}

fn finish(outcomes: &[Outcome]) -> ExitCode {
    for outcome in outcomes {
        println!("{}", outcome.to_json());
    }
    if any_failed(outcomes) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
