use super::Store;
use crate::workflow::inquiry::Inquiry;
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use std::time::{SystemTime, UNIX_EPOCH};

impl Store {
    pub fn save_replies(&self, id: &str, report: &serde_json::Value) -> Result<()> {
        let job = self.inquiry(id)?;
        ensure!(
            report["source"] == job.chat && report["complete"] == false,
            "Unexpected reply source o completeness claim."
        );
        let document = serde_json::to_string(report)?;
        ensure!(
            document.len() <= 2_000_000,
            "Sobrang laki ng reply evidence."
        );
        let fingerprint = crate::workflow::identity::fingerprint(&["reply-evidence", &document]);
        self.connection.execute("INSERT OR IGNORE INTO reply_evidence(inquiry_id,fingerprint,document) VALUES (?1,?2,?3)", params![id, fingerprint, document])?;
        crate::events::emit_workflow("inquiry.replies_recorded", "success", id);
        Ok(())
    }

    pub fn draft(&self, inquiry: &Inquiry) -> Result<Inquiry> {
        self.connection.execute("INSERT OR IGNORE INTO inquiries(id,account,search_id,listing_id,chat,purpose,message,approval_fingerprint,status) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'draft')", params![inquiry.id,inquiry.account,inquiry.search_id,inquiry.listing_id,inquiry.chat,inquiry.purpose,inquiry.message,inquiry.approval_fingerprint])?;
        let existing = self.inquiry(&inquiry.id)?;
        ensure!(
            existing.approval_fingerprint == inquiry.approval_fingerprint,
            "May existing inquiry para sa intent na ito na iba ang content/listing. Hindi io-overwrite o ise-send ulit; gamitin ang existing job o explicit follow-up purpose."
        );
        crate::events::emit_workflow("inquiry.draft_recorded", "success", &inquiry.id);
        Ok(existing)
    }

    pub fn inquiry(&self, id: &str) -> Result<Inquiry> {
        self.connection.query_row("SELECT id,account,search_id,listing_id,chat,purpose,message,approval_fingerprint,status,approved_until,receipt FROM inquiries WHERE id=?1", [id], map_inquiry).context("Hindi makita ang inquiry ID.")
    }

    pub fn approve(&self, id: &str, fingerprint: &str, ttl: u64) -> Result<Inquiry> {
        ensure!(
            (60..=3600).contains(&ttl),
            "Approval lifetime: 60–3600 seconds lang."
        );
        let expiry = now()? + i64::try_from(ttl)?;
        let changed = self.connection.execute("UPDATE inquiries SET status='approved',approved_until=?1 WHERE id=?2 AND approval_fingerprint=?3 AND status IN ('draft','approved')", params![expiry, id, fingerprint])?;
        ensure!(
            changed == 1,
            "Fingerprint mismatch o non-approvable state; walang approval change."
        );
        crate::events::emit_workflow("inquiry.approved", "success", id);
        self.inquiry(id)
    }

    // Mental model: an immediate transaction validates approval and rate limits, then claims once.
    // Persist before browser submission; an uncertain remote result is never automatically retried.
    pub fn claim(&mut self, id: &str, fingerprint: &str) -> Result<Inquiry> {
        let time = now()?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let job = transaction.query_row("SELECT id,account,search_id,listing_id,chat,purpose,message,approval_fingerprint,status,approved_until,receipt FROM inquiries WHERE id=?1", [id], map_inquiry)?;
        ensure!(
            job.status == "approved"
                && job.approval_fingerprint == fingerprint
                && job.approved_until.is_some_and(|until| until > time),
            "Valid, unexpired exact-payload approval ang kailangan; walang send."
        );
        enforce_rate_limit(&transaction, &job.account, time)?;
        let changed = transaction.execute("UPDATE inquiries SET status='sending',attempted_at=?1,approved_until=NULL WHERE id=?2 AND status='approved'", params![time, id])?;
        ensure!(
            changed == 1,
            "Na-claim na ang inquiry; walang duplicate send."
        );
        transaction.commit()?;
        crate::events::emit_workflow("inquiry.claimed", "success", id);
        Ok(job)
    }

    pub fn finish(&self, id: &str, observed: bool) -> Result<()> {
        let status = if observed { "sent" } else { "uncertain" };
        let receipt = if observed {
            "new outgoing UI evidence observed; not proof of recipient delivery"
        } else {
            "submission outcome requires manual review; never automatically resend"
        };
        let changed = self.connection.execute(
            "UPDATE inquiries SET status=?1,receipt=?2 WHERE id=?3 AND status='sending'",
            params![status, receipt, id],
        )?;
        ensure!(
            changed == 1,
            "Hindi ma-finalize ang claimed inquiry; manual review required."
        );
        crate::events::emit_workflow("inquiry.finished", status, id);
        Ok(())
    }

    pub fn reconcile(&self, id: &str, sent: bool, evidence: &str) -> Result<Inquiry> {
        ensure!(
            !evidence.trim().is_empty() && evidence.len() <= 1000,
            "Kailangan ang bounded manual reconciliation evidence."
        );
        let changed = self.connection.execute(
            "UPDATE inquiries SET status=?1,receipt=?2 WHERE id=?3 AND status='uncertain'",
            params![if sent { "sent" } else { "cancelled" }, evidence, id],
        )?;
        ensure!(
            changed == 1,
            "Uncertain inquiries lang ang puwedeng i-reconcile; walang automatic retry."
        );
        crate::events::emit_workflow("inquiry.reconciled", "success", id);
        self.inquiry(id)
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        let changed = self.connection.execute("UPDATE inquiries SET status='cancelled',approved_until=NULL WHERE id=?1 AND status IN ('draft','approved')", [id])?;
        ensure!(
            changed == 1,
            "Draft o approved inquiry lang ang puwedeng i-cancel."
        );
        crate::events::emit_workflow("inquiry.cancelled", "success", id);
        Ok(())
    }
}

fn enforce_rate_limit(connection: &rusqlite::Connection, account: &str, time: i64) -> Result<()> {
    let count: i64 = connection.query_row(
        "SELECT count(*) FROM inquiries WHERE account=?1 AND attempted_at>?2",
        params![account, time.saturating_sub(86400)],
        |r| r.get(0),
    )?;
    ensure!(
        count < 5,
        "Hanggang limang inquiry attempts bawat account sa rolling 24 hours."
    );
    let latest: Option<i64> = connection.query_row("SELECT attempted_at FROM inquiries WHERE account=?1 AND attempted_at IS NOT NULL ORDER BY attempted_at DESC LIMIT 1", [account], |r| r.get(0)).optional()?;
    ensure!(
        latest.is_none_or(|last| time >= last.saturating_add(60)),
        "Maghintay ng 60 seconds sa pagitan ng inquiry attempts."
    );
    Ok(())
}

pub(super) fn now() -> Result<i64> {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("Invalid system clock.")?
            .as_secs(),
    )
    .context("System clock exceeds SQLite integer range.")
}

fn map_inquiry(row: &rusqlite::Row<'_>) -> rusqlite::Result<Inquiry> {
    Ok(Inquiry {
        id: row.get(0)?,
        account: row.get(1)?,
        search_id: row.get(2)?,
        listing_id: row.get(3)?,
        chat: row.get(4)?,
        purpose: row.get(5)?,
        message: row.get(6)?,
        approval_fingerprint: row.get(7)?,
        status: row.get(8)?,
        approved_until: row.get(9)?,
        receipt: row.get(10)?,
    })
}
