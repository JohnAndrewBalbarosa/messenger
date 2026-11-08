use super::Store;
use crate::{
    housing::listing::{Listing, ListingInput, field_evidence, monthly_rent},
    workflow::identity::{fingerprint, normalized_content},
};
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

#[derive(Default, Serialize)]
pub struct ImportOutcome {
    pub inserted: usize,
    pub updated: usize,
    pub unchanged: usize,
}

impl Store {
    // Mental model: validate the whole batch first; one transaction persists stable identities and versions.
    pub fn import(&mut self, inputs: &[ListingInput]) -> Result<ImportOutcome> {
        ensure!(
            !inputs.is_empty() && inputs.len() <= 500,
            "Kailangan ang 1–500 listing records."
        );
        let listings = inputs
            .iter()
            .map(build_listing)
            .collect::<Result<Vec<_>>>()?;
        let transaction = self.connection.transaction()?;
        let mut outcome = ImportOutcome::default();
        for listing in listings {
            let existing: Option<String> = transaction
                .query_row(
                    "SELECT fingerprint FROM listings WHERE id=?1",
                    [&listing.id],
                    |r| r.get(0),
                )
                .optional()?;
            match existing.as_deref() {
                None => outcome.inserted += 1,
                Some(old) if old == listing.fingerprint => outcome.unchanged += 1,
                Some(_) => outcome.updated += 1,
            }
            let document = serde_json::to_string(&listing)?;
            transaction.execute("INSERT INTO listings(id,source,fingerprint,document) VALUES (?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET fingerprint=excluded.fingerprint,document=excluded.document,updated_at=unixepoch()", params![listing.id, listing.source, listing.fingerprint, document])?;
            transaction.execute(
                "INSERT OR IGNORE INTO listing_versions(listing_id,fingerprint) VALUES (?1,?2)",
                params![listing.id, listing.fingerprint],
            )?;
        }
        transaction.commit()?;
        crate::events::emit("housing.listings_imported", "success");
        Ok(outcome)
    }

    pub fn listing(&self, id: &str) -> Result<Listing> {
        let document: String = self
            .connection
            .query_row("SELECT document FROM listings WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .context("Hindi makita ang listing ID.")?;
        serde_json::from_str(&document).context("Invalid stored listing document.")
    }

    pub fn listings(&self) -> Result<Vec<Listing>> {
        let mut statement = self
            .connection
            .prepare("SELECT document FROM listings ORDER BY updated_at DESC,id LIMIT 500")?;
        let documents = statement
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        documents
            .iter()
            .map(|d| serde_json::from_str(d).context("Invalid stored listing document."))
            .collect()
    }
}

fn build_listing(input: &ListingInput) -> Result<Listing> {
    let source = input.validate()?;
    Ok(Listing {
        id: fingerprint(&["facebook-post", &source]),
        fingerprint: fingerprint(&["content-v1", &normalized_content(&input.text)]),
        source,
        text: input.text.clone(),
        posted_at: input.posted_at.clone(),
        rent_pesos: monthly_rent(&input.text),
        location_evidence: field_evidence(&input.text, &["location:", "address:"]),
        availability_evidence: field_evidence(&input.text, &["available:", "availability:"]),
    })
}
