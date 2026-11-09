use crate::{
    browser,
    cli::MessageCommand,
    config::{self, State},
    storage::{SendOutcome, Store},
    workflow::inquiry::{validate_account, validate_message},
};
use anyhow::{Context, Result, ensure};

// Mental model: validate and preview without a browser; on explicit confirmation claim one
// attempt, send once headlessly, record sent / not_sent / uncertain. Never retry.
pub(super) async fn run(state: &State, command: MessageCommand) -> Result<()> {
    match command {
        MessageCommand::Send {
            account_id,
            chat,
            text,
            text_file,
            confirm_send,
        } => {
            let text = match (text, text_file) {
                (Some(text), None) => text,
                (None, Some(path)) => String::from_utf8(config::read_bounded(&path, 4000)?)
                    .context("UTF-8 text file ang kailangan.")?,
                _ => anyhow::bail!("Isa lang sa --text o --text-file."),
            };
            validate_account(&account_id)?;
            validate_message(&text)?;
            ensure!(
                state.load()?.contains(&chat),
                "Wala sa allowlist ang chat. Patakbuhin muna: allow add <URL>"
            );
            if !confirm_send {
                return print(&serde_json::json!({
                    "kind": "message_preview", "sent": false,
                    "account": account_id, "chat": chat, "message": text,
                    "next": "Suriin ang eksaktong text at chat, tapos ulitin na may --confirm-send."
                }));
            }
            let mut store = Store::open(&state.root.join("workflows.sqlite3"))
                .context("Hindi mabuksan ang message ledger.")?;
            let id = store.claim_message(&account_id, &chat, &text)?;
            let result = browser::send_message(state, &account_id, &chat, &text).await;
            let outcome = match &result {
                Ok(()) => SendOutcome::Sent,
                Err(error) if browser::was_not_submitted(error) => SendOutcome::NotSent,
                Err(_) => SendOutcome::Uncertain,
            };
            let status = store
                .finish_message(id, outcome)
                .context("Hindi ma-record ang send outcome; tingnan ang thread, huwag i-retry.")?;
            print(&serde_json::json!({"kind": "message_send", "status": status, "chat": chat}))?;
            result
        }
    }
}

fn print(value: &serde_json::Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}
