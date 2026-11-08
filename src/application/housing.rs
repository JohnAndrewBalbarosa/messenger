use crate::{
    browser,
    cli::HousingCommand,
    config::{self, State},
    housing::{listing::ListingInput, shortlist},
    storage::Store,
};
use anyhow::{Context, Result, ensure};

// Mental model: collect or import evidence, persist once, then compare without inventing facts.
pub(super) async fn run(state: &State, command: HousingCommand) -> Result<()> {
    let mut store = Store::open(&state.root.join("workflows.sqlite3"))
        .context("Hindi mabuksan ang housing workflow storage.")?;
    match command {
        HousingCommand::Import { input } => {
            let bytes = config::read_bounded(&input, 2_000_000)?;
            let inputs: Vec<ListingInput> = serde_json::from_slice(&bytes)
                .map_err(|_| anyhow::anyhow!("Invalid listing JSON; tingnan ang README schema."))?;
            let result = store.import(&inputs).context(
                "Hindi ma-import ang listing evidence; walang partial batch na pinersist.",
            )?;
            print(&serde_json::json!({"kind":"housing_import", "result":result}))
        }
        HousingCommand::Collect {
            source,
            max_posts,
            acknowledge_platform_permission,
        } => {
            ensure!(
                acknowledge_platform_permission,
                "Kailangan ang platform permission acknowledgement."
            );
            let posts = browser::collect_housing(state, &source, max_posts as usize).await?;
            let result = store
                .import(&posts)
                .context("Hindi ma-persist ang collected listing evidence.")?;
            print(
                &serde_json::json!({"kind":"housing_collection","result":result,"complete":false,"coverage":"Bounded rendered posts only; no OCR, full-history, source completeness, or listing authenticity guarantee."}),
            )
        }
        HousingCommand::Shortlist { location, max_rent } => {
            let listings = store
                .listings()
                .context("Hindi mabasa ang stored listings.")?;
            let candidates = shortlist::compare(&listings, &location, max_rent);
            print(
                &serde_json::json!({"kind":"housing_shortlist","location_keyword":location,"candidates":candidates,"complete":false,"requires_review":true,"coverage":"Latest 500 stored posts; keyword/budget hints, not verified distance, commute, or availability. Reposts remain separate pending review."}),
            )
        }
    }
}

fn print(value: &serde_json::Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}
