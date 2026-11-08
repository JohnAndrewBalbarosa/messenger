use crate::config::canonical_thread;
use anyhow::{Result, ensure};
use fantoccini::Client;
use std::time::Duration;

pub(super) async fn verify_thread(client: &Client, chat: &str) -> Result<()> {
    ensure!(
        is_authenticated(client).await?,
        "Expired ang login; gamitin ang login command."
    );
    let blocker = client.execute(
        "const dialogs=Array.from(document.querySelectorAll('[role=\"dialog\"]')).filter(e=>e.getClientRects().length); return dialogs.some(e=>/account you restricted/i.test(e.innerText||'')) ? 'restricted_account' : (dialogs.length ? 'dialog' : null);", vec![]).await
        .map_err(|_| anyhow::anyhow!("Hindi ma-check ang conversation dialog state."))?;
    ensure!(
        blocker != "restricted_account",
        "May restricted-account dialog. Ikaw ang magdesisyon sa browser; hindi ito dini-dismiss ng CLI."
    );
    ensure!(
        blocker.is_null(),
        "May Messenger dialog na humaharang. Tapusin ito manually; walang prompt na dini-dismiss ng CLI."
    );
    let current = client
        .current_url()
        .await
        .map_err(|_| anyhow::anyhow!("Hindi ma-verify ang thread location."))?;
    ensure!(
        canonical_thread(current.as_str().trim_end_matches('/'))
            .ok()
            .as_deref()
            == Some(chat),
        "Hindi tumugma ang selected thread; walang content na binasa."
    );
    Ok(())
}

pub(super) async fn manual_login(client: &Client) -> Result<()> {
    client
        .goto("https://www.facebook.com/messages/")
        .await
        .map_err(|_| anyhow::anyhow!("Hindi mabuksan ang Messenger login."))?;
    eprintln!(
        "Mag-login sa Chrome window. Ikaw ang mag-enter ng password, 2FA, at encryption PIN. May 5 minuto; Ctrl+C para huminto."
    );
    let wait = async {
        for _ in 0..150 {
            if is_authenticated(client).await? {
                eprintln!(
                    "Authenticated na. May 30 segundo para tapusin ang encryption restore/PIN kung kailangan."
                );
                tokio::time::sleep(Duration::from_secs(30)).await;
                return Ok(());
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        anyhow::bail!("Hindi nakumpirma ang login sa loob ng 5 minuto.")
    };
    tokio::select! {
        result = wait => result,
        _ = tokio::signal::ctrl_c() => Err(anyhow::anyhow!("Na-cancel ang login.")),
    }
}

pub(super) async fn is_authenticated(client: &Client) -> Result<bool> {
    let url = client
        .current_url()
        .await
        .map_err(|_| anyhow::anyhow!("Hindi ma-check ang browser location."))?;
    ensure!(
        matches!(
            url.host_str(),
            Some("www.facebook.com" | "facebook.com" | "www.messenger.com" | "messenger.com")
        ),
        "Unexpected browser domain; itinigil ang session."
    );
    let cookies = client
        .get_all_cookies()
        .await
        .map_err(|_| anyhow::anyhow!("Hindi ma-check ang login state."))?;
    Ok(cookies
        .iter()
        .any(|cookie| cookie.name() == "c_user" && !cookie.value().is_empty()))
}
