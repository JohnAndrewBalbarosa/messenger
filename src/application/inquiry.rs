use crate::{
    browser,
    cli::InquiryCommand,
    config::{self, State},
    housing::shortlist,
    storage::Store,
    workflow::inquiry::Inquiry,
};
use anyhow::{Context, Result, ensure};

// Mental model: preview an immutable intent, approve its fingerprint, claim once, record outcome.
pub(super) async fn run(state: &State, command: InquiryCommand) -> Result<()> {
    let mut store = Store::open(&state.root.join("workflows.sqlite3"))
        .context("Hindi mabuksan ang inquiry storage.")?;
    match command {
        InquiryCommand::Prepare {
            account_id,
            search_id,
            listing_id,
            chat,
            purpose,
            message_file,
            destination,
        } => {
            let listing = store.listing(&listing_id)?;
            let text = match message_file {
                Some(path) => read_text(&path, 4000)?,
                None => shortlist::inquiry_text(&listing, &destination),
            };
            let draft =
                Inquiry::draft(&account_id, &search_id, &listing_id, &chat, &purpose, &text)?;
            print_job(&store.draft(&draft).context("Hindi ma-save ang draft: existing intent conflict o storage failure; walang automatic replacement.")?)
        }
        InquiryCommand::Show { id } => print_job(&store.inquiry(&id)?),
        InquiryCommand::Replies { id } => {
            let job = store.inquiry(&id)?;
            let report = browser::read_replies(state, &job.account, &job.chat).await?;
            store
                .save_replies(&id, &report)
                .context("Hindi ma-record ang reply evidence.")?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(())
        }
        InquiryCommand::Approve {
            id,
            fingerprint,
            ttl,
        } => print_job(&store.approve(&id, &fingerprint, ttl)?),
        InquiryCommand::Send {
            id,
            fingerprint,
            confirm_send,
        } => {
            ensure!(confirm_send, "Kailangan ang explicit --confirm-send.");
            let job = store.claim(&id, &fingerprint).context("Hindi ma-claim ang send: check exact approval, expiry, state, at rate limits sa README.")?;
            let result = browser::send_inquiry(state, &job.account, &job.chat, &job.message).await;
            store.finish(&id, result.is_ok()).context(
                "Hindi ma-record ang send outcome; manual review required, huwag i-retry.",
            )?;
            result?;
            print_job(&store.inquiry(&id)?)
        }
        InquiryCommand::Reconcile {
            id,
            outcome,
            evidence_file,
        } => {
            let evidence = read_text(&evidence_file, 1000)?;
            print_job(&store.reconcile(&id, outcome == "sent", &evidence)?)
        }
        InquiryCommand::Cancel { id } => {
            store.cancel(&id)?;
            print_job(&store.inquiry(&id)?)
        }
    }
}

fn read_text(path: &std::path::Path, maximum: u64) -> Result<String> {
    String::from_utf8(config::read_bounded(path, maximum)?)
        .context("UTF-8 text file ang kailangan.")
}

fn print_job(job: &Inquiry) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(job)?);
    Ok(())
}
