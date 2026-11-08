use super::{Client, Duration, canonical_thread, events, is_authenticated, tasks};
use crate::tasks::Message;
use anyhow::{Context, Result, ensure};

// Mental model: visit only allowlisted URLs, wait for readable rows, then emit one complete report.
pub(super) async fn scan_allowed(client: &Client, chats: &[String]) -> Result<()> {
    let mut messages = vec![];
    for chat in chats {
        client
            .goto(chat)
            .await
            .map_err(|_| anyhow::anyhow!("Hindi mabuksan ang allowed chat."))?;
        ensure!(
            is_authenticated(client).await?,
            "Expired ang login; patakbuhin ulit ang login command."
        );
        let mut rows = None;
        for _ in 0..15 {
            let current = client
                .current_url()
                .await
                .map_err(|_| anyhow::anyhow!("Hindi ma-verify ang thread location."))?;
            ensure!(
                canonical_thread(current.as_str()).ok().as_ref() == Some(chat),
                "Hindi tumugma ang current thread sa allowlist; walang content na binasa."
            );
            let value = client
                .execute(include_str!("../read_rows.js"), vec![])
                .await
                .map_err(|_| {
                    anyhow::anyhow!(
                        "Hindi mabasa ang rendered rows; posibleng nagbago ang Messenger UI."
                    )
                })?;
            let texts: Vec<String> = serde_json::from_value(value)
                .map_err(|_| anyhow::anyhow!("Unexpected browser extraction result."))?;
            if !texts.is_empty() {
                rows = Some(texts);
                break;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        let texts = rows.context("Walang readable rows: empty chat, locked encryption, o unsupported UI. Hindi ito zero-task confirmation.")?;
        messages.extend(texts.into_iter().map(|text| Message {
            text,
            sender: None,
            source: chat.clone(),
        }));
        events::emit("chat.read_rendered_rows", "success");
    }
    tasks::print_report(&messages)
}
