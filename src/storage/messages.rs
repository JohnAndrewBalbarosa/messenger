use super::{Store, actions::now};
use crate::workflow::identity::fingerprint;
use anyhow::{Result, ensure};
use rusqlite::{TransactionBehavior, params};

pub const DAILY_LIMIT: i64 = 20;
pub const SPACING_SECONDS: i64 = 30;
pub const DUPLICATE_WINDOW_SECONDS: i64 = 3600;

pub enum SendOutcome {
    /// New outgoing UI evidence observed after the click.
    Sent,
    /// Failed before the Send button was clicked; nothing was submitted.
    NotSent,
    /// Clicked (or interrupted) without confirmation; review the thread manually.
    Uncertain,
}

impl Store {
    // Mental model: an immediate transaction checks limits and duplicates, then claims one attempt.
    // Only the payload fingerprint is stored; the message text never enters the ledger.
    pub fn claim_message(&mut self, account: &str, chat: &str, message: &str) -> Result<i64> {
        let time = now()?;
        let payload = fingerprint(&["direct-message", account, chat, message]);
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let active: i64 = transaction.query_row(
            "SELECT count(*) FROM direct_messages WHERE account=?1 AND status='sending'",
            [account],
            |r| r.get(0),
        )?;
        ensure!(
            active == 0,
            "May message pang naka-sending; walang bagong send."
        );
        let counted = "account=?1 AND status IN ('sending','sent','uncertain')";
        let recent: i64 = transaction.query_row(
            &format!("SELECT count(*) FROM direct_messages WHERE {counted} AND attempted_at>?2"),
            params![account, time.saturating_sub(86_400)],
            |r| r.get(0),
        )?;
        ensure!(
            recent < DAILY_LIMIT,
            "Hanggang {DAILY_LIMIT} direct messages bawat account sa rolling 24 hours."
        );
        let latest: Option<i64> = transaction.query_row(
            &format!("SELECT max(attempted_at) FROM direct_messages WHERE {counted}"),
            [account],
            |r| r.get(0),
        )?;
        ensure!(
            latest.is_none_or(|last| time >= last.saturating_add(SPACING_SECONDS)),
            "Maghintay ng {SPACING_SECONDS} seconds sa pagitan ng direct messages."
        );
        let duplicate: i64 = transaction.query_row(
            "SELECT count(*) FROM direct_messages WHERE fingerprint=?1 AND status IN ('sending','sent','uncertain') AND attempted_at>?2",
            params![payload, time.saturating_sub(DUPLICATE_WINDOW_SECONDS)],
            |r| r.get(0),
        )?;
        ensure!(
            duplicate == 0,
            "Parehong message sa parehong chat sa loob ng isang oras; walang duplicate send."
        );
        transaction.execute(
            "INSERT INTO direct_messages(account,chat,fingerprint,status,attempted_at) VALUES (?1,?2,?3,'sending',?4)",
            params![account, chat, payload, time],
        )?;
        let id = transaction.last_insert_rowid();
        transaction.commit()?;
        crate::events::emit("message.claimed", "success");
        Ok(id)
    }

    pub fn finish_message(&self, id: i64, outcome: SendOutcome) -> Result<&'static str> {
        let (status, receipt) = match outcome {
            SendOutcome::Sent => (
                "sent",
                "new outgoing UI evidence observed; not proof of recipient delivery",
            ),
            SendOutcome::NotSent => (
                "not_sent",
                "failed before the Send click; nothing submitted",
            ),
            SendOutcome::Uncertain => (
                "uncertain",
                "submission outcome requires manual review; never automatically resend",
            ),
        };
        let changed = self.connection.execute(
            "UPDATE direct_messages SET status=?1,receipt=?2 WHERE id=?3 AND status='sending'",
            params![status, receipt, id],
        )?;
        ensure!(
            changed == 1,
            "Hindi ma-finalize ang message attempt; manual review required."
        );
        crate::events::emit("message.finished", status);
        Ok(status)
    }
}
