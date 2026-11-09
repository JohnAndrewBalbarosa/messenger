use super::identity::fingerprint;
use crate::config::canonical_thread;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Inquiry {
    pub id: String,
    pub account: String,
    pub search_id: String,
    pub listing_id: String,
    pub chat: String,
    pub purpose: String,
    pub message: String,
    pub approval_fingerprint: String,
    pub status: String,
    pub approved_until: Option<i64>,
    pub receipt: Option<String>,
}

impl Inquiry {
    pub fn draft(
        account: &str,
        search_id: &str,
        listing_id: &str,
        chat: &str,
        purpose: &str,
        message: &str,
    ) -> Result<Self> {
        validate_account(account)?;
        validate_label(search_id)?;
        validate_label(purpose)?;
        ensure!(
            listing_id.len() == 64 && listing_id.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid listing ID."
        );
        validate_message(message)?;
        let chat = canonical_thread(chat)?;
        let id = fingerprint(&["inquiry", account, search_id, &chat, purpose]);
        let approval_fingerprint = fingerprint(&["approval", &id, listing_id, message]);
        Ok(Self {
            id,
            account: account.to_owned(),
            search_id: search_id.to_owned(),
            listing_id: listing_id.to_owned(),
            chat,
            purpose: purpose.to_owned(),
            message: message.to_owned(),
            approval_fingerprint,
            status: "draft".to_owned(),
            approved_until: None,
            receipt: None,
        })
    }
}

pub fn validate_account(account: &str) -> Result<()> {
    ensure!(
        !account.is_empty() && account.len() <= 40 && account.bytes().all(|b| b.is_ascii_digit()),
        "Numeric Facebook account ID ang kailangan; hindi password o cookie."
    );
    Ok(())
}

pub fn validate_message(message: &str) -> Result<()> {
    ensure!(
        !message.trim().is_empty()
            && message.len() <= 4000
            && !message
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t'),
        "Kailangan ang message na 1–4000 bytes, walang unsupported control characters."
    );
    Ok(())
}

pub fn validate_label(value: &str) -> Result<()> {
    ensure!(
        !value.is_empty()
            && value.len() <= 80
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        "Search/purpose ID: 1–80 ASCII letters, digits, hyphen o underscore."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_and_reposts_do_not_create_another_initial_inquiry() {
        let first = Inquiry::draft(
            "123",
            "eastwood",
            &"a".repeat(64),
            "https://messenger.com/t/456",
            "initial",
            "Hello",
        )
        .unwrap();
        let second = Inquiry::draft(
            "123",
            "eastwood",
            &"b".repeat(64),
            "https://www.facebook.com/messages/t/456",
            "initial",
            "Changed wording",
        )
        .unwrap();
        assert_eq!(first.id, second.id);
        assert_ne!(first.approval_fingerprint, second.approval_fingerprint);
        let followup = Inquiry::draft(
            "123",
            "eastwood",
            &"a".repeat(64),
            "https://messenger.com/t/456",
            "followup-1",
            "Hello",
        )
        .unwrap();
        assert_ne!(first.id, followup.id);
    }
}
