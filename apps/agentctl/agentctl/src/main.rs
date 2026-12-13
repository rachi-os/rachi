//! `agentctl`: accounts and limits of AI agents. Wiring only; each command
//! lives in its module.

mod accounts;
mod context;
mod daemon;
mod errors;
mod init;
mod migrate;
mod providers;
mod real;
mod render;
mod run;
mod service;
mod share;

use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use context::Context;
use providers::ProviderFlag;
use rachi_agent::{AgentError, OutputFlags, Report, emit};
use serde_json::{Value, json};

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
    /// The providers and what each can do
    Providers,
    /// The saved accounts
    List {
        #[command(flatten)]
        provider: ProviderFlag,
    },
    /// Create the store and its master key; running it again changes nothing
    Init,
    /// Save the login Claude Code uses now as an account
    Add {
        /// The account's name
        name: String,
        /// Overwrite an account of this name that holds another login
        #[arg(long)]
        replace: bool,
        #[command(flatten)]
        provider: ProviderFlag,
    },
    /// Delete an account
    Remove {
        name: String,
        #[command(flatten)]
        provider: ProviderFlag,
    },
    /// Make an account the live login
    Use {
        name: String,
        #[command(flatten)]
        provider: ProviderFlag,
    },
    /// Accounts with their limits and subscription
    Status {
        /// Ask the running daemon instead of reading the limits here
        #[arg(long)]
        daemon: bool,
        #[command(flatten)]
        provider: ProviderFlag,
    },
    /// Show or change the policy: no key lists it all, a key shows it, a key and a value sets it
    Config {
        key: Option<String>,
        value: Option<String>,
        #[command(flatten)]
        provider: ProviderFlag,
    },
    /// Run the daemon: holds the key, answers on a socket, collects limits and switches accounts
    Daemon,
    /// Run a command under an account: <provider>/<account> -- <command>
    Run {
        /// `<provider>/<account>`
        target: String,
        /// The command and its arguments
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
    /// Give another place its own tokens for the agents: --for dev
    Share(share::Arguments),
    /// Bring accounts over from another tool
    Migrate {
        #[command(subcommand)]
        command: migrate::Command,
    },
    /// Print a schema of the output
    Schema {
        #[arg(value_enum)]
        name: SchemaName,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum SchemaName {
    /// Exit codes and every error id
    Errors,
}

fn execute(command: &Command) -> Result<Report<Value>, AgentError> {
    if let Command::Schema { name } = command {
        return match name {
            SchemaName::Errors => errors::schema().map(|schema| Report::ok(schema, "")),
        };
    }
    let context = Context::new(std::env::vars().collect())?;
    match command {
        Command::Providers => providers::run(&context),
        Command::Init => init::run(&context),
        Command::List { .. } => accounts::list(&context),
        Command::Add { name, replace, .. } => accounts::add(&context, name, *replace),
        Command::Remove { name, .. } => accounts::remove(&context, name),
        Command::Use { name, .. } => accounts::use_account(&context, name),
        Command::Status { daemon: true, .. } => accounts::status_from_daemon(&context),
        Command::Status { .. } => accounts::status(&context),
        Command::Daemon => {
            daemon::run(&context)?;
            Ok(Report::ok(json!({ "stopped": true }), "stopped"))
        }
        Command::Config { key, value, .. } => {
            accounts::config(&context, key.as_deref(), value.as_deref())
        }
        Command::Run { target, .. } => run::run(&context, target),
        Command::Share(arguments) => share::run(&context, arguments),
        Command::Migrate { command } => migrate::run(command, &context),
        Command::Schema { .. } => unreachable!("answered above"),
    }
}

fn main() -> ExitCode {
    let cli = match rachi_agent::parse::<Cli>() {
        Ok(cli) => cli,
        Err(code) => return code.into(),
    };
    emit(execute(&cli.command), cli.output.json).into()
}
