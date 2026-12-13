//! `agentctl`: accounts and limits of AI agents.

use clap::Parser;

#[derive(Parser)]
#[command(name = "agentctl", version, about = "Accounts and limits of AI agents")]
struct Cli {}

fn main() {
    Cli::parse();
}
