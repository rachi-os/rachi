//! `agentctl`: accounts and limits of AI agents. Wiring only; each command
//! lives in its module.

mod migrate;

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rachi_agent::{OutputFlags, emit};

#[derive(Parser)]
#[command(name = "agentctl", version, about = "Accounts and limits of AI agents")]
struct Cli {
    #[command(flatten)]
    output: OutputFlags,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Bring accounts over from another tool
    Migrate {
        #[command(subcommand)]
        command: migrate::Command,
    },
}

fn main() -> ExitCode {
    let cli = match rachi_agent::parse::<Cli>() {
        Ok(cli) => cli,
        Err(code) => return code.into(),
    };
    let environment = std::env::vars().collect();
    let code = match &cli.command {
        Command::Migrate { command } => emit(migrate::run(command, &environment), cli.output.json),
    };
    code.into()
}
