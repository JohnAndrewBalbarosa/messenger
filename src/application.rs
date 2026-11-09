use crate::{
    browser,
    cli::{AllowCommand, Cli, Command},
    config::{self, State},
    tasks,
};
use anyhow::Result;

mod housing;
mod inquiry;
mod message;

// Mental model: validate local state, perform one explicit command, then close the browser.
pub async fn run(cli: Cli) -> Result<()> {
    if let Command::Analyze { input } = cli.command {
        let bytes = config::read_bounded(&input, 2_000_000)?;
        let messages: Vec<tasks::Message> = serde_json::from_slice(&bytes)
            .map_err(|_| anyhow::anyhow!("Invalid message JSON; tingnan ang README schema."))?;
        return tasks::print_report(&messages);
    }
    let state = State::open()?;
    let _lock = state.lock()?;
    match cli.command {
        Command::Housing { command } => housing::run(&state, command).await,
        Command::Inquiry { command } => inquiry::run(&state, command).await,
        Command::Message { command } => message::run(&state, command).await,
        Command::Login => browser::login(&state).await,
        Command::Scan => {
            let chats = state.load()?;
            anyhow::ensure!(
                !chats.is_empty(),
                "Walang allowed chats. Gamitin ang allow add <URL>."
            );
            browser::scan(&state, &chats).await
        }
        Command::Chats { limit } => browser::browse(&state, None, limit, None).await,
        Command::Search {
            query,
            limit,
            open_result,
        } => browser::browse(&state, Some(&query), limit, open_result).await,
        Command::History { chat, max_messages } => {
            browser::history(&state, &chat, max_messages).await
        }
        Command::Allow { command } => {
            let mut chats = state.load()?;
            match command {
                AllowCommand::Add { url } => {
                    let url = config::canonical_thread(&url)?;
                    if !chats.contains(&url) {
                        anyhow::ensure!(chats.len() < 50, "Hanggang 50 chats lang muna.");
                        chats.push(url);
                    }
                    state.save(&chats)?;
                }
                AllowCommand::Remove { url } => {
                    let url = config::canonical_thread(&url)?;
                    chats.retain(|chat| chat != &url);
                    state.save(&chats)?;
                }
                AllowCommand::List => println!("{}", serde_json::to_string_pretty(&chats)?),
            }
            Ok(())
        }
        Command::Analyze { .. } => unreachable!(),
    }
}
