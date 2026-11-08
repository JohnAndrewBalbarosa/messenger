use super::{Client, Duration, verify_thread};
use anyhow::{Result, ensure};
use serde_json::json;

// Mental model: bind account and exact thread, refuse an existing matching send,
// compose once, click once, then observe new outgoing evidence. Never retry submission.
pub(super) async fn submit(
    client: &Client,
    account: &str,
    chat: &str,
    message: &str,
) -> Result<()> {
    client
        .goto(chat)
        .await
        .map_err(|_| anyhow::anyhow!("Hindi mabuksan ang approved recipient."))?;
    wait_for_thread(client, chat).await?;
    verify_account(client, account).await?;
    ensure!(
        outgoing_count(client, message).await? == 0,
        "May matching outgoing message na; kailangan ng manual reconciliation, hindi resend."
    );
    let prepared = client
        .execute(
            include_str!("composer.js"),
            vec![json!("prepare"), json!(message)],
        )
        .await
        .map_err(|_| anyhow::anyhow!("Hindi ma-prepare ang approved message."))?;
    ensure!(
        prepared["ok"] == true,
        "Unsupported o nonempty composer; walang send na kinumpirma."
    );
    verify_thread(client, chat).await?;
    verify_account(client, account).await?;
    let submitted = client
        .execute(
            include_str!("composer.js"),
            vec![json!("submit"), json!(message)],
        )
        .await
        .map_err(|_| {
            anyhow::anyhow!("Uncertain ang submission; huwag i-retry nang walang reconciliation.")
        })?;
    ensure!(submitted["ok"] == true, "Hindi nakumpirma ang Send action.");
    for _ in 0..10 {
        verify_thread(client, chat).await?;
        if outgoing_count(client, message).await? > 0 {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    anyhow::bail!(
        "Uncertain ang delivery; tingnan ang thread bago magdesisyon. Walang automatic resend."
    )
}

async fn wait_for_thread(client: &Client, chat: &str) -> Result<()> {
    for _ in 0..10 {
        verify_thread(client, chat).await?;
        let ready = client.execute("return !!document.querySelector('[role=\"main\"] [role=\"textbox\"][contenteditable=\"true\"]');", vec![]).await.map_err(|_| anyhow::anyhow!("Hindi ma-check ang composer readiness."))?;
        if ready == true {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    anyhow::bail!("Hindi ready ang recipient composer.")
}

pub(super) async fn verify_account(client: &Client, expected: &str) -> Result<()> {
    let cookies = client
        .get_all_cookies()
        .await
        .map_err(|_| anyhow::anyhow!("Hindi ma-verify ang sending account."))?;
    ensure!(
        cookies
            .iter()
            .any(|cookie| cookie.name() == "c_user" && cookie.value() == expected),
        "Hindi tumugma ang approved account; walang send."
    );
    Ok(())
}

async fn outgoing_count(client: &Client, message: &str) -> Result<u64> {
    let value = client
        .execute(include_str!("outgoing.js"), vec![json!(message)])
        .await
        .map_err(|_| anyhow::anyhow!("Hindi mabasa ang outgoing confirmation."))?;
    value
        .as_u64()
        .ok_or_else(|| anyhow::anyhow!("Unsupported outgoing evidence; kailangan ng review."))
}
