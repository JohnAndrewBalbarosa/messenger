use super::{Client, Duration, events, tasks, verify_thread};
use anyhow::{Result, ensure};
use std::collections::HashSet;

// Mental model: verify the selected URL before every snapshot, collect bounded rows,
// scroll only the conversation container, stop on stalled progress; never claim completeness.
pub(super) async fn read(client: &Client, chat: &str, maximum: u32) -> Result<()> {
    let report = collect(client, chat, maximum).await?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

pub(super) async fn collect(
    client: &Client,
    chat: &str,
    maximum: u32,
) -> Result<serde_json::Value> {
    client
        .goto(chat)
        .await
        .map_err(|_| anyhow::anyhow!("Hindi mabuksan ang selected chat."))?;
    let mut messages = Vec::new();
    let mut seen = HashSet::new();
    let mut stalled = 0;
    let mut stop_reason = "scroll_budget";
    for _ in 0..20 {
        verify_thread(client, chat).await?;
        let value = client
            .execute(include_str!("../read_rows.js"), vec![])
            .await
            .map_err(|_| anyhow::anyhow!("Hindi mabasa ang history rows."))?;
        let rows: Vec<String> = serde_json::from_value(value)
            .map_err(|_| anyhow::anyhow!("Unexpected history extraction result."))?;
        let added = collect_rows(&mut messages, &mut seen, rows, chat, maximum);
        stalled = if added == 0 { stalled + 1 } else { 0 };
        if messages.len() >= maximum as usize {
            stop_reason = "message_limit";
            break;
        }
        if stalled >= 4 {
            stop_reason = "no_new_rows";
            break;
        }
        let moved = client
            .execute(include_str!("scroll.js"), vec![])
            .await
            .map_err(|_| anyhow::anyhow!("Hindi ma-scroll ang conversation container."))?;
        if moved != true && !messages.is_empty() {
            stop_reason = "no_scrollable_container";
            break;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    ensure!(
        !messages.is_empty(),
        "Walang readable history: locked encryption, empty chat, o unsupported UI; hindi ito zero-task confirmation."
    );
    verify_thread(client, chat).await?;
    let conversation_label = client.execute("return document.querySelector('[role=\"main\"] [role=\"log\"]')?.getAttribute('aria-label')?.slice(0,300) || null;", vec![]).await
        .map_err(|_| anyhow::anyhow!("Hindi mabasa ang conversation metadata."))?;
    events::emit("chat.history", "success");
    Ok(serde_json::json!({
    "kind": "message_history", "source": chat, "conversation_label": conversation_label, "messages_examined": messages.len(),
        "messages": messages, "tasks": tasks::extract_candidates(&messages),
        "complete": false, "stop_reason": stop_reason, "requires_review": true,
        "coverage": "Bounded DOM rows, not guaranteed individual messages. Recent viewport first, older batches after; not chronological. Identical row text collapsed, sender/time unverified. Source is conversation URL, not message permalink."
    }))
}

fn collect_rows(
    messages: &mut Vec<tasks::Message>,
    seen: &mut HashSet<String>,
    rows: Vec<String>,
    chat: &str,
    maximum: u32,
) -> usize {
    let before = messages.len();
    for text in rows {
        if messages.len() >= maximum as usize {
            break;
        }
        let text: String = text.trim().chars().take(8000).collect();
        if !text.is_empty() && seen.insert(text.clone()) {
            messages.push(tasks::Message {
                text,
                sender: None,
                source: chat.into(),
            });
        }
    }
    messages.len() - before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_snapshots_are_bounded_and_preserve_source() {
        let mut messages = Vec::new();
        let mut seen = HashSet::new();
        assert_eq!(
            collect_rows(
                &mut messages,
                &mut seen,
                vec![" ".into(), "one".into(), "one".into()],
                "thread",
                2
            ),
            1
        );
        assert_eq!(
            collect_rows(
                &mut messages,
                &mut seen,
                vec!["one".into(), "two".into(), "three".into()],
                "thread",
                2
            ),
            1
        );
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1].text, "two");
        assert_eq!(messages[1].source, "thread");
        assert!(messages[1].sender.is_none());
    }
}
