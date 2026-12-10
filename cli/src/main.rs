mod ai_check;
mod audit;
mod check;
mod dns;
mod google;
mod http;
mod init;
mod job;
mod ping;
mod report;
mod robot;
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
    /// Fetch the live site like a crawler and list what's missing, ranked, each gap marked addison, beedle or owner. Exits 1 only when the audit can't start
    Audit(audit::Args),
    /// Add the Google site-verification TXT record through Cloudflare. Safe to re-run.
    /// Run under `midna secret exec CLOUDFLARE_API_TOKEN -- …` in the website repo
    Dns(dns::Args),
    /// Submit the sitemap to Search Console and tell IndexNow about new, changed and gone
    /// addresses. Run under `midna secret exec GOOGLE_ADC,INDEXNOW_KEY -- …` in the website repo
    Ping(ping::Args),
    /// Print the week's visits by source and channel, key events by source and Google searches,
    /// each against the week before, as JSON. Read-only. Run under
    /// `midna secret exec GOOGLE_ADC -- …` in the website repo. Exits 1 when a part fails
    Report(report::Args),
    /// Keep the monthly AI check: which businesses ChatGPT, Claude, Perplexity and Gemini name
    /// for the site's questions and which pages they cite, one file a month in
    /// docs/marketing/ai-check/. Nothing here reaches the web
    AiCheck(ai_check::Args),
    /// Make the site's robot account an owner of the Search Console domain property, for when
    /// Search Console refuses to add it: it verifies the domain with its own TXT record. Safe to
    /// re-run. Run under `midna secret exec GOOGLE_ADC,CLOUDFLARE_API_TOKEN -- …` in the website repo
    RobotOwner(robot::Args),
}

fn main() -> ExitCode {
    let code = match Cli::parse().command {
        Command::Init(args) => init::run(args),
        Command::Check(args) => check::run(args),
        Command::Audit(args) => audit::run(args),
        Command::Dns(args) => dns::run(args),
        Command::Ping(args) => ping::run(args),
        Command::Report(args) => report::run(args),
        Command::AiCheck(args) => ai_check::run(args),
        Command::RobotOwner(args) => robot::run(args),
    };
    ExitCode::from(code)
}
