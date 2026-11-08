use super::{Client, Duration, canonical_thread, events, is_authenticated};
use anyhow::{Result, ensure};
use fantoccini::Locator;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Deserialize, Serialize)]
struct Chat {
    url: String,
    context: String,
}

// Mental model: open inbox, optionally search only a verified input, then read thread links.
pub(super) async fn browse(
    client: &Client,
    query: Option<&str>,
    limit: u32,
    open_result: Option<u32>,
) -> Result<()> {
    client
        .goto("https://www.facebook.com/messages/")
        .await
        .map_err(|_| anyhow::anyhow!("Hindi mabuksan ang Messenger inbox."))?;
    wait_for_inbox(client).await?;
    if let Some(query) = query {
        return super::search::run(client, query, limit, open_result).await;
    }
    let mut chats = Vec::new();
    for _ in 0..10 {
        ensure!(
            is_authenticated(client).await?,
            "Expired ang login habang nagdi-discover."
        );
        let value = client
            .execute(include_str!("links.js"), vec![])
            .await
            .map_err(|_| anyhow::anyhow!("Hindi mabasa ang conversation links."))?;
        let extracted: Vec<Chat> = serde_json::from_value(value)
            .map_err(|_| anyhow::anyhow!("Unexpected conversation extraction result."))?;
        chats = validated_chats(extracted, limit, query);
        if !chats.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    ensure!(
        !chats.is_empty(),
        "Walang readable thread links: no matches, locked session, o unsupported Messenger UI. Hindi ito proof na walang relevant chats."
    );
    events::emit("chats.discovery", "success");
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "kind": if query.is_some() { "conversation_search" } else { "recent_chats" },
            "query": query, "chats": chats, "complete": false,
            "coverage": "Visible thread links lang; UI ranking, search scope, at completeness ay unverified. Context is untrusted rendered text, not verified message evidence.",
            "requires_review": true
        }))?
    );
    Ok(())
}

async fn wait_for_inbox(client: &Client) -> Result<()> {
    for _ in 0..15 {
        if is_authenticated(client).await? {
            let ready = client.execute("return !!document.querySelector('a[href*=\"/messages/t/\"], input[placeholder], input[aria-label]');", vec![]).await
                .map_err(|_| anyhow::anyhow!("Hindi ma-check ang inbox readiness."))?;
            if ready == true {
                return Ok(());
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    anyhow::bail!(
        "Walang ready inbox; gamitin ang login at tapusin ang encryption restore kung kailangan."
    )
}

pub(super) async fn search_conversations(client: &Client, query: &str) -> Result<()> {
    // Only a visible, text-like INPUT explicitly labelled search. Never contenteditable/composer.
    let selector = "input[placeholder='Search Messenger' i], input[aria-label='Search Messenger' i], input[placeholder='Search in Messenger' i], input[aria-label='Search in Messenger' i]";
    let mut visible = Vec::new();
    for _ in 0..15 {
        let inputs = client
            .find_all(Locator::Css(selector))
            .await
            .map_err(|_| anyhow::anyhow!("Hindi makita ang Messenger search input."))?;
        for input in inputs {
            if input
                .is_displayed()
                .await
                .map_err(|_| anyhow::anyhow!("Hindi ma-verify ang search input visibility."))?
            {
                visible.push(input);
            }
        }
        if !visible.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    ensure!(
        visible.len() == 1,
        "Ambiguous o unsupported search UI; walang text na inilagay."
    );
    let input = &visible[0];
    let kind = input
        .attr("type")
        .await
        .map_err(|_| anyhow::anyhow!("Hindi ma-verify ang search input type."))?;
    ensure!(
        matches!(kind.as_deref(), None | Some("text" | "search")),
        "Hindi safe na search input; itinigil."
    );
    input
        .click()
        .await
        .map_err(|_| anyhow::anyhow!("Hindi ma-focus ang search input."))?;
    input
        .clear()
        .await
        .map_err(|_| anyhow::anyhow!("Hindi ma-clear ang search input."))?;
    input
        .send_keys(query)
        .await
        .map_err(|_| anyhow::anyhow!("Hindi mailagay ang search query."))?;
    // Search suggestions load without Enter: never activate an arbitrary result automatically.
    tokio::time::sleep(Duration::from_secs(3)).await;
    events::emit("chats.search_input", "success");
    Ok(())
}

fn validated_chats(chats: Vec<Chat>, limit: u32, query: Option<&str>) -> Vec<Chat> {
    let mut seen = HashSet::new();
    chats
        .into_iter()
        .filter_map(|chat| {
            let url = canonical_thread(&chat.url).ok()?;
            if let Some(query) = query {
                let context = chat.context.to_lowercase();
                if !query
                    .to_lowercase()
                    .split_whitespace()
                    .all(|word| context.contains(word))
                {
                    return None;
                }
            }
            seen.insert(url.clone()).then_some(Chat {
                url,
                context: chat.context.chars().take(1000).collect(),
            })
        })
        .take(limit as usize)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_canonical_bounded_deduplicated_and_not_external() {
        let rows = vec![
            Chat {
                url: "https://evil.test/messages/t/1".into(),
                context: "bad".into(),
            },
            Chat {
                url: "https://www.messenger.com/t/1".into(),
                context: "a".repeat(1200),
            },
            Chat {
                url: "https://www.facebook.com/messages/t/1".into(),
                context: "duplicate".into(),
            },
            Chat {
                url: "https://www.facebook.com/messages/t/2".into(),
                context: "second".into(),
            },
        ];
        let chats = validated_chats(rows, 1, None);
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].url, "https://www.facebook.com/messages/t/1");
        assert_eq!(chats[0].context.len(), 1000);
    }

    #[test]
    fn search_excludes_unrelated_sidebar_links() {
        let chats = validated_chats(
            vec![
                Chat {
                    url: "https://www.facebook.com/messages/t/1".into(),
                    context: "Other chat".into(),
                },
                Chat {
                    url: "https://www.facebook.com/messages/t/2".into(),
                    context: "EXPO — CS team".into(),
                },
            ],
            20,
            Some("cs expo"),
        );
        assert_eq!(chats.len(), 1);
        assert!(chats[0].url.ends_with("/2"));
    }
}
