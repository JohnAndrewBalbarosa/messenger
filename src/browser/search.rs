use super::{Client, Duration, canonical_thread, discovery, events, is_authenticated};
use anyhow::{Result, ensure};
use fantoccini::Locator;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
struct SearchResult {
    context: String,
    url: Option<String>,
    selection: usize,
}

// Mental model: read matching suggestion labels, optionally open one explicitly selected
// conversation, verify its title and canonical URL; never interpret href="#" as a thread.
pub(super) async fn run(
    client: &Client,
    query: &str,
    limit: u32,
    selection: Option<u32>,
) -> Result<()> {
    discovery::search_conversations(client, query).await?;
    let mut results = Vec::new();
    for _ in 0..10 {
        ensure!(
            is_authenticated(client).await?,
            "Expired ang search session."
        );
        let value = client.execute(
            "return Array.from(document.querySelectorAll('[role=\"listbox\"] [role=\"option\"]')).filter(e=>e.getClientRects().length).slice(0,100).map(e=>(e.innerText||'').trim().slice(0,1000));", vec![]).await
            .map_err(|_| anyhow::anyhow!("Hindi mabasa ang search suggestions."))?;
        let labels: Vec<String> = serde_json::from_value(value)
            .map_err(|_| anyhow::anyhow!("Unexpected search suggestions."))?;
        results = matching_results(labels, query, limit);
        if !results.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    ensure!(
        !results.is_empty(),
        "Walang matching conversation suggestions; no match o unsupported UI, hindi proof na walang relevant messages."
    );
    if let Some(selection) = selection {
        let result = results
            .get_mut(selection as usize - 1)
            .ok_or_else(|| anyhow::anyhow!("Wala ang selected search result."))?;
        result.url = Some(resolve_conversation(client, &result.context).await?);
        results.retain(|result| result.url.is_some());
    }
    events::emit("chats.search_results", "success");
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "kind": "conversation_search", "query": query, "chats": results,
            "complete": false, "requires_review": true,
            "coverage": "Matching visible suggestions only. Null URL needs --open-result N; opening may mark Seen. Resolved URL verified against conversation title. Not full-message search or message permalinks."
        }))?
    );
    Ok(())
}

fn matching_results(labels: Vec<String>, query: &str, limit: u32) -> Vec<SearchResult> {
    let query = query.to_lowercase();
    let mut results = Vec::new();
    for context in labels {
        let lower = context.to_lowercase();
        let title = lower.lines().next().unwrap_or("");
        if title.starts_with("search messages")
            || lower.lines().any(|line| {
                matches!(
                    line.trim(),
                    "school" | "page" | "public figure" | "community"
                )
            })
        {
            continue;
        }
        if !query.split_whitespace().all(|word| title.contains(word))
            || results
                .iter()
                .any(|result: &SearchResult| result.context == context)
        {
            continue;
        }
        results.push(SearchResult {
            context,
            url: None,
            selection: results.len() + 1,
        });
        if results.len() >= limit as usize {
            break;
        }
    }
    results
}

async fn resolve_conversation(client: &Client, context: &str) -> Result<String> {
    let options = client
        .find_all(Locator::Css("[role='listbox'] [role='option']"))
        .await
        .map_err(|_| anyhow::anyhow!("Hindi makita ang selected suggestion."))?;
    let mut matching = Vec::new();
    for option in options {
        if option.is_displayed().await.unwrap_or(false)
            && option
                .text()
                .await
                .map_err(|_| anyhow::anyhow!("Hindi ma-verify ang suggestion label."))?
                .trim()
                == context.trim()
        {
            matching.push(option);
        }
    }
    ensure!(
        matching.len() == 1,
        "Ambiguous selected suggestion; walang binuksan."
    );
    let anchor = matching[0]
        .find(Locator::Css("a"))
        .await
        .map_err(|_| anyhow::anyhow!("Unsupported suggestion link; walang binuksan."))?;
    let href = anchor
        .attr("href")
        .await
        .map_err(|_| anyhow::anyhow!("Hindi ma-verify ang suggestion target."))?;
    ensure!(
        href.as_deref() == Some("#"),
        "Unexpected suggestion target; walang binuksan."
    );
    anchor
        .click()
        .await
        .map_err(|_| anyhow::anyhow!("Hindi mabuksan ang selected conversation."))?;
    let title = context.lines().next().unwrap_or("").trim();
    for _ in 0..15 {
        ensure!(
            is_authenticated(client).await?,
            "Expired ang session habang nagre-resolve."
        );
        let value = client.execute("return Array.from(document.querySelectorAll('[role=\"main\"] [role=\"log\"]')).map(e=>e.getAttribute('aria-label')||'');", vec![]).await
            .map_err(|_| anyhow::anyhow!("Hindi ma-verify ang conversation title."))?;
        let labels: Vec<String> = serde_json::from_value(value)
            .map_err(|_| anyhow::anyhow!("Unexpected conversation title metadata."))?;
        if labels.len() == 1
            && labels[0]
                .strip_prefix("Messages in conversation titled ")
                .is_some_and(|label| label.trim() == title)
        {
            let current = client
                .current_url()
                .await
                .map_err(|_| anyhow::anyhow!("Hindi ma-verify ang resolved URL."))?;
            return canonical_thread(current.as_str().trim_end_matches('/'));
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    anyhow::bail!("Hindi nakumpirma ang selected title at URL; huwag gamitin ang stale thread URL.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_suggestions_never_fabricate_urls_or_include_message_search_and_pages() {
        let results = matching_results(
            vec![
                "Search messages for CS Expo".into(),
                "CS EXPO 2026\nSchool".into(),
                "CS EXPO logistics\nA, B and 20 others".into(),
                "CS EXPO logistics\nA, B and 20 others".into(),
                "Other chat".into(),
            ],
            "CS Expo",
            20,
        );
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].selection, 1);
        assert!(results[0].url.is_none());
    }
}
