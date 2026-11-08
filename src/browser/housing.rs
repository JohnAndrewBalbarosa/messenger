use super::{Client, Duration, is_authenticated};
use crate::housing::listing::{ListingInput, collection_source};
use anyhow::{Result, ensure};
use std::collections::HashSet;

// Mental model: navigate one explicit source, inspect bounded rendered posts, stop on stalls.
pub(super) async fn collect(
    client: &Client,
    source: &str,
    maximum: usize,
) -> Result<Vec<ListingInput>> {
    let source = collection_source(source)?;
    client
        .goto(&source)
        .await
        .map_err(|_| anyhow::anyhow!("Hindi mabuksan ang housing source."))?;
    let mut posts = Vec::new();
    let mut seen = HashSet::new();
    let mut stalled = 0;
    for _ in 0..8 {
        verify_source(client, &source).await?;
        let value = client
            .execute(include_str!("posts.js"), vec![])
            .await
            .map_err(|_| anyhow::anyhow!("Hindi mabasa ang rendered posts."))?;
        let rows: Vec<ListingInput> = serde_json::from_value(value)
            .map_err(|_| anyhow::anyhow!("Unsupported post extraction result."))?;
        let before = posts.len();
        for row in rows {
            let identity = row.validate()?;
            if seen.insert(identity) {
                posts.push(row);
            }
            if posts.len() >= maximum {
                break;
            }
        }
        if posts.len() >= maximum {
            break;
        }
        stalled = if posts.len() == before {
            stalled + 1
        } else {
            0
        };
        if stalled >= 3 {
            break;
        }
        client
            .execute(
                "window.scrollBy(0, Math.min(window.innerHeight, 900)); return true;",
                vec![],
            )
            .await
            .map_err(|_| anyhow::anyhow!("Hindi ma-scroll ang source."))?;
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    ensure!(
        !posts.is_empty(),
        "Walang supported rendered post evidence; hindi ito patunay na walang listings."
    );
    Ok(posts)
}

async fn verify_source(client: &Client, source: &str) -> Result<()> {
    ensure!(
        is_authenticated(client).await?,
        "Expired ang login; gamitin ang manual login command."
    );
    let current = client
        .current_url()
        .await
        .map_err(|_| anyhow::anyhow!("Hindi ma-verify ang collection source."))?;
    ensure!(
        collection_source(current.as_str()).ok().as_deref() == Some(source),
        "Nagbago ang source location; collection stopped."
    );
    let blocked = client.execute("return Array.from(document.querySelectorAll('[role=\"dialog\"]')).some(e => e.getClientRects().length);", vec![]).await.map_err(|_| anyhow::anyhow!("Hindi ma-check ang source blockers."))?;
    ensure!(
        blocked == false,
        "May dialog o account restriction; walang automatic dismissal."
    );
    Ok(())
}
