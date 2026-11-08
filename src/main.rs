mod application;
mod browser;
mod cli;
mod config;
mod events;
mod housing;
mod storage;
mod tasks;
mod workflow;

use clap::Parser;
use cli::Cli;

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    events::emit("command.started", "running");
    match application::run(cli).await {
        Ok(()) => {
            events::emit("command.finished", "success");
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            events::emit("command.finished", "failure");
            // Errors are curated at boundaries; never print raw browser errors or page data.
            eprintln!("Hindi natuloy: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
