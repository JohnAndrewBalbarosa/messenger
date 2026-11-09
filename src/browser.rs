use crate::{
    config::{State, canonical_thread},
    events, tasks,
};
use anyhow::Result;
use fantoccini::Client;
use std::time::Duration;

mod auth;
mod discovery;
mod history;
mod housing;
mod outreach;
mod scan;
mod search;
mod session;

use auth::{is_authenticated, verify_thread};

/// Marks a failure that happened before the Send click, so nothing was submitted.
/// Any other send error must be treated as uncertain and never retried automatically.
#[derive(Debug)]
pub struct NotSubmitted(anyhow::Error);

impl std::fmt::Display for NotSubmitted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for NotSubmitted {}

pub(crate) fn not_submitted(error: anyhow::Error) -> anyhow::Error {
    anyhow::Error::new(NotSubmitted(error))
}

pub fn was_not_submitted(error: &anyhow::Error) -> bool {
    error.downcast_ref::<NotSubmitted>().is_some()
}

/// Headless send of one exact text to one exact thread; same guarded composer path as inquiries.
pub async fn send_message(state: &State, account: &str, chat: &str, message: &str) -> Result<()> {
    send_inquiry(state, account, chat, message).await
}

pub async fn browse(
    state: &State,
    query: Option<&str>,
    limit: u32,
    open_result: Option<u32>,
) -> Result<()> {
    session::run(state, async |client: &Client| {
        discovery::browse(client, query, limit, open_result).await
    })
    .await
}

pub async fn history(state: &State, chat: &str, maximum: u32) -> Result<()> {
    let chat = canonical_thread(chat)?;
    session::run(state, async |client: &Client| {
        history::read(client, &chat, maximum).await
    })
    .await
}

pub async fn login(state: &State) -> Result<()> {
    session::login(state).await
}

pub async fn scan(state: &State, chats: &[String]) -> Result<()> {
    session::run(state, async |client: &Client| {
        scan::scan_allowed(client, chats).await
    })
    .await
}

pub async fn collect_housing(
    state: &State,
    source: &str,
    maximum: usize,
) -> Result<Vec<crate::housing::listing::ListingInput>> {
    let mut posts = None;
    session::run(state, async |client: &Client| {
        posts = Some(housing::collect(client, source, maximum).await?);
        Ok(())
    })
    .await?;
    posts.ok_or_else(|| anyhow::anyhow!("Walang collection result."))
}

pub async fn send_inquiry(state: &State, account: &str, chat: &str, message: &str) -> Result<()> {
    session::run(state, async |client: &Client| {
        outreach::submit(client, account, chat, message).await
    })
    .await
}

pub async fn read_replies(state: &State, account: &str, chat: &str) -> Result<serde_json::Value> {
    let mut report = None;
    session::run(state, async |client: &Client| {
        client
            .goto(chat)
            .await
            .map_err(|_| anyhow::anyhow!("Hindi mabuksan ang inquiry thread."))?;
        outreach::verify_account(client, account).await?;
        report = Some(history::collect(client, chat, 100).await?);
        Ok(())
    })
    .await?;
    report.ok_or_else(|| anyhow::anyhow!("Walang reply evidence."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_marked_errors_count_as_not_submitted() {
        let marked = not_submitted(anyhow::anyhow!("composer not ready"));
        assert!(was_not_submitted(&marked));
        assert_eq!(marked.to_string(), "composer not ready");
        assert!(!was_not_submitted(&anyhow::anyhow!("click timed out")));
        let wrapped: Result<()> = Err(marked);
        let wrapped = anyhow::Context::context(wrapped, "outer").unwrap_err();
        assert!(was_not_submitted(&wrapped), "context keeps the marker");
    }
}
