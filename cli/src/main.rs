mod check;
mod init;
mod secrets;
mod site_file;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "addison",
    version,
    about = "Sets up and reports on a live website's promotion. Reads and writes the site file, docs/marketing/promotion.md"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write the site file if it's missing, then check it. Never overwrites. Exits 1 on errors
    Init(init::Args),
    /// Check the site file against the schema. Writes nothing. Exits 1 on errors
    Check(check::Args),
}

fn main() -> ExitCode {
    let code = match Cli::parse().command {
        Command::Init(args) => init::run(args),
        Command::Check(args) => check::run(args),
    };
    ExitCode::from(code)
}
