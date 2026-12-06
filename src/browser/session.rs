use crate::{config::State, events};
use anyhow::{Context, Result};
use fantoccini::{Client, ClientBuilder};
use serde_json::json;
use std::time::Duration;

const DRIVER: &str = "http://127.0.0.1:9515";

// Mental model: open the dedicated profile, run one operation, always attempt bounded cleanup.
pub(super) async fn run<F>(state: &State, operation: F) -> Result<()>
where
    F: AsyncFnOnce(&Client) -> Result<()>,
{
    // A connection failure happens before any page action, so nothing can have been submitted.
    let client = connect(state, true).await.map_err(super::not_submitted)?;
    let result = tokio::select! {
        result = operation(&client) => result,
        _ = tokio::signal::ctrl_c() => Err(anyhow::anyhow!("Na-cancel ang browser operation.")),
    };
    close_session(client, result).await
}

pub(super) async fn login(state: &State) -> Result<()> {
    let client = connect(state, false).await?;
    let result = super::auth::manual_login(&client).await;
    close_session(client, result).await
}

async fn connect(state: &State, headless: bool) -> Result<Client> {
    let profile = state.root.join("browser-profile");
    let mut args = vec![
        format!("--user-data-dir={}", profile.display()),
        "--disable-extensions".into(),
    ];
    if headless {
        args.push("--headless=new".into());
    }
    let mut chrome_options = json!({"args": args});
    // Optional: point ChromeDriver at a portable Chrome (e.g. Chrome for Testing).
    if let Ok(binary) = std::env::var("MESSENGER_CHROME_BINARY")
        && !binary.trim().is_empty()
    {
        chrome_options["binary"] = json!(binary);
    }
    let caps = json!({"browserName": "chrome", "goog:chromeOptions": chrome_options,
        "timeouts": {"pageLoad": 30000, "script": 10000, "implicit": 0}});
    events::emit("browser.connect", "running");
    tokio::time::timeout(
        Duration::from_secs(45),
        ClientBuilder::rustls()?
            .capabilities(caps.as_object().unwrap().clone())
            .connect(DRIVER),
    )
    .await
    .context("Nag-timeout ang browser connection.")?
    .map_err(|_| {
        anyhow::anyhow!(
            "Hindi makakonekta sa ChromeDriver sa 127.0.0.1:9515. Tingnan ang setup sa README."
        )
    })
}

async fn close_session(client: Client, result: Result<()>) -> Result<()> {
    let closed = tokio::time::timeout(Duration::from_secs(15), client.close()).await;
    if !matches!(closed, Ok(Ok(()))) {
        events::emit("browser.close", "failure");
        if result.is_ok() {
            anyhow::bail!(
                "Hindi nakumpirma ang browser cleanup; isara ang dedicated Chrome window."
            );
        }
    } else {
        events::emit("browser.close", "success");
    }
    result
}
