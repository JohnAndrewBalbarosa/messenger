use super::*;
use crate::{housing::listing::ListingInput, workflow::inquiry::Inquiry};
use messages::SendOutcome;

#[test]
fn simultaneous_claims_allow_only_one_worker() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workflow.sqlite3");
    let (first, job) = setup(&path);
    let second = Store::open(&path).unwrap();
    first
        .approve(&job.id, &job.approval_fingerprint, 900)
        .unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let handles: Vec<_> = [first, second]
        .into_iter()
        .map(|mut store| {
            let barrier = barrier.clone();
            let job = job.clone();
            std::thread::spawn(move || {
                barrier.wait();
                store.claim(&job.id, &job.approval_fingerprint).is_ok()
            })
        })
        .collect();
    assert_eq!(
        handles
            .into_iter()
            .map(|h| usize::from(h.join().unwrap()))
            .sum::<usize>(),
        1
    );
}

#[test]
fn rolling_daily_limit_includes_uncertain_and_sent_attempts() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, first) = setup(&dir.path().join("workflow.sqlite3"));
    for index in 0..5 {
        let purpose = format!("approved-followup-{index}");
        let job = Inquiry::draft(
            "123",
            "eastwood-2026",
            &first.listing_id,
            &first.chat,
            &purpose,
            "Synthetic test inquiry",
        )
        .unwrap();
        store.draft(&job).unwrap();
        store
            .approve(&job.id, &job.approval_fingerprint, 900)
            .unwrap();
        store.claim(&job.id, &job.approval_fingerprint).unwrap();
        store.finish(&job.id, index % 2 == 0).unwrap();
        store
            .connection
            .execute(
                "UPDATE inquiries SET attempted_at=unixepoch()-61 WHERE id=?1",
                [&job.id],
            )
            .unwrap();
    }
    store
        .approve(&first.id, &first.approval_fingerprint, 900)
        .unwrap();
    assert!(store.claim(&first.id, &first.approval_fingerprint).is_err());
}

#[test]
fn unsupported_schema_fails_before_changes_and_reply_evidence_deduplicates() {
    let dir = tempfile::tempdir().unwrap();
    let future = dir.path().join("future.sqlite3");
    let connection = rusqlite::Connection::open(&future).unwrap();
    connection.execute_batch("PRAGMA user_version=3;").unwrap();
    assert!(Store::open(&future).is_err());
    assert_eq!(
        connection
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
    assert_eq!(
        connection
            .query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "delete"
    );
    let (store, job) = setup(&dir.path().join("workflow.sqlite3"));
    let report = serde_json::json!({"source":job.chat,"complete":false,"messages":[{"text":"Synthetic availability reply"}]});
    store.save_replies(&job.id, &report).unwrap();
    store.save_replies(&job.id, &report).unwrap();
    assert_eq!(
        store
            .connection
            .query_row("SELECT count(*) FROM reply_evidence", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert!(
        store
            .save_replies(
                &job.id,
                &serde_json::json!({"source":"wrong","complete":false})
            )
            .is_err()
    );
}

fn setup(path: &std::path::Path) -> (Store, Inquiry) {
    let mut store = Store::open(path).unwrap();
    store
        .import(&[ListingInput {
            source: "https://www.facebook.com/groups/1/posts/2".into(),
            text: "Location: Eastwood\nMonthly rent: PHP 8,000".into(),
            posted_at: None,
        }])
        .unwrap();
    let listing = store.listings().unwrap().remove(0);
    let job = Inquiry::draft(
        "123",
        "eastwood-2026",
        &listing.id,
        "https://messenger.com/t/456",
        "initial",
        "Hello po\nAvailable pa?",
    )
    .unwrap();
    store.draft(&job).unwrap();
    (store, job)
}

#[test]
fn approval_claim_duplicate_and_reopen_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workflow.sqlite3");
    let (mut store, job) = setup(&path);
    assert!(store.claim(&job.id, &job.approval_fingerprint).is_err());
    assert!(store.approve(&job.id, "wrong", 900).is_err());
    store
        .approve(&job.id, &job.approval_fingerprint, 900)
        .unwrap();
    store.claim(&job.id, &job.approval_fingerprint).unwrap();
    assert!(store.claim(&job.id, &job.approval_fingerprint).is_err());
    drop(store);
    let mut store = Store::open(&path).unwrap();
    assert_eq!(store.inquiry(&job.id).unwrap().status, "uncertain");
    assert!(
        store
            .approve(&job.id, &job.approval_fingerprint, 900)
            .is_err()
    );
    assert!(store.claim(&job.id, &job.approval_fingerprint).is_err());
    store
        .reconcile(&job.id, true, "Manually verified outgoing message")
        .unwrap();
    assert_eq!(store.inquiry(&job.id).unwrap().status, "sent");
}

#[test]
fn content_edits_conflict_and_listing_edits_keep_identity() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, job) = setup(&dir.path().join("workflow.sqlite3"));
    assert_eq!(store.draft(&job).unwrap().id, job.id);
    let changed = Inquiry::draft(
        "123",
        "eastwood-2026",
        &job.listing_id,
        &job.chat,
        "initial",
        "Changed text",
    )
    .unwrap();
    assert!(store.draft(&changed).is_err());
    let input = ListingInput {
        source: "https://facebook.com/groups/1/posts/2/?ref=share".into(),
        text: "Monthly rent: 9000".into(),
        posted_at: Some("2 hours ago".into()),
    };
    assert_eq!(
        store.import(std::slice::from_ref(&input)).unwrap().updated,
        1
    );
    assert_eq!(store.import(&[input]).unwrap().unchanged, 1);
    assert_eq!(store.listings().unwrap()[0].id, job.listing_id);
    assert_eq!(
        store
            .connection
            .query_row("SELECT count(*) FROM listing_versions", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[test]
fn expired_approval_and_cross_connection_claim_are_safe() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workflow.sqlite3");
    let (mut first, job) = setup(&path);
    let mut second = Store::open(&path).unwrap();
    first
        .approve(&job.id, &job.approval_fingerprint, 60)
        .unwrap();
    first
        .connection
        .execute("UPDATE inquiries SET approved_until=0", [])
        .unwrap();
    assert!(first.claim(&job.id, &job.approval_fingerprint).is_err());
    first
        .approve(&job.id, &job.approval_fingerprint, 900)
        .unwrap();
    first.claim(&job.id, &job.approval_fingerprint).unwrap();
    assert!(second.claim(&job.id, &job.approval_fingerprint).is_err());
    first.finish(&job.id, true).unwrap();
    assert!(second.claim(&job.id, &job.approval_fingerprint).is_err());
}

#[test]
fn rate_limits_and_batch_validation_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, job) = setup(&dir.path().join("workflow.sqlite3"));
    store
        .approve(&job.id, &job.approval_fingerprint, 900)
        .unwrap();
    store.claim(&job.id, &job.approval_fingerprint).unwrap();
    store.finish(&job.id, false).unwrap();
    let followup = Inquiry::draft(
        "123",
        "eastwood-2026",
        &job.listing_id,
        &job.chat,
        "followup-1",
        "Follow up",
    )
    .unwrap();
    store.draft(&followup).unwrap();
    store
        .approve(&followup.id, &followup.approval_fingerprint, 900)
        .unwrap();
    assert!(
        store
            .claim(&followup.id, &followup.approval_fingerprint)
            .is_err()
    );
    store
        .connection
        .execute(
            "UPDATE inquiries SET attempted_at=unixepoch()-61 WHERE id=?1",
            [&job.id],
        )
        .unwrap();
    store
        .claim(&followup.id, &followup.approval_fingerprint)
        .unwrap();
    store.finish(&followup.id, true).unwrap();
    let invalid = ListingInput {
        source: "https://evil.test/".into(),
        text: "private".into(),
        posted_at: None,
    };
    assert!(store.import(&[invalid]).is_err());
    assert_eq!(store.listings().unwrap().len(), 1);
}

#[test]
fn direct_messages_claim_once_and_record_outcomes_without_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workflow.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let chat = "https://www.facebook.com/messages/t/456";
    let first = store.claim_message("123", chat, "Synthetic hello").unwrap();
    assert!(
        store.claim_message("123", chat, "Other text").is_err(),
        "an active send blocks another claim"
    );
    assert_eq!(
        store.finish_message(first, SendOutcome::Sent).unwrap(),
        "sent"
    );
    assert!(store.finish_message(first, SendOutcome::Sent).is_err());
    let stored: String = store
        .connection
        .query_row("SELECT group_concat(account||chat||fingerprint||coalesce(receipt,'')) FROM direct_messages", [], |r| r.get(0))
        .unwrap();
    assert!(
        !stored.contains("Synthetic hello"),
        "text is never persisted"
    );
    assert!(
        store.claim_message("123", chat, "Other text").is_err(),
        "spacing applies after a sent attempt"
    );
    store
        .connection
        .execute(
            "UPDATE direct_messages SET attempted_at=attempted_at-31",
            [],
        )
        .unwrap();
    assert!(
        store.claim_message("123", chat, "Synthetic hello").is_err(),
        "same text to the same chat within an hour is a duplicate"
    );
    let second = store.claim_message("123", chat, "Other text").unwrap();
    assert_eq!(
        store.finish_message(second, SendOutcome::NotSent).unwrap(),
        "not_sent"
    );
    let retry = store.claim_message("123", chat, "Other text").unwrap();
    drop(store);
    let reopened = Store::open(&path).unwrap();
    let status: String = reopened
        .connection
        .query_row(
            "SELECT status FROM direct_messages WHERE id=?1",
            [retry],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        status, "uncertain",
        "interrupted sends recover as uncertain"
    );
}

#[test]
fn direct_message_daily_limit_counts_sent_and_uncertain_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("workflow.sqlite3")).unwrap();
    let chat = "https://www.facebook.com/messages/t/456";
    for index in 0..messages::DAILY_LIMIT {
        let id = store
            .claim_message("123", chat, &format!("Synthetic {index}"))
            .unwrap();
        let outcome = if index % 2 == 0 {
            SendOutcome::Sent
        } else {
            SendOutcome::Uncertain
        };
        store.finish_message(id, outcome).unwrap();
        store
            .connection
            .execute(
                "UPDATE direct_messages SET attempted_at=attempted_at-31",
                [],
            )
            .unwrap();
    }
    assert!(store.claim_message("123", chat, "One too many").is_err());
    assert!(
        store
            .claim_message("999", chat, "Different account")
            .is_ok(),
        "limits are per account"
    );
}

#[test]
fn version_one_database_migrates_without_losing_inquiries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workflow.sqlite3");
    let (store, job) = setup(&path);
    store
        .connection
        .execute_batch("DROP TABLE direct_messages; PRAGMA user_version=1;")
        .unwrap();
    drop(store);
    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.inquiry(&job.id).unwrap().status, "draft");
    assert_eq!(
        reopened
            .connection
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
}
