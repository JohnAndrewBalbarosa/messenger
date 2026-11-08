use super::listing::Listing;
use serde::Serialize;

#[derive(Serialize)]
pub struct Candidate<'a> {
    pub listing: &'a Listing,
    pub location_keyword_match: bool,
    pub budget_status: &'static str,
    pub missing_information: Vec<&'static str>,
    pub commute_verified: bool,
    pub same_content_as: Vec<&'a str>,
}

pub fn compare<'a>(
    listings: &'a [Listing],
    location: &str,
    maximum_rent: Option<u64>,
) -> Vec<Candidate<'a>> {
    let location = location.to_lowercase();
    let mut candidates: Vec<_> = listings
        .iter()
        .map(|listing| {
            let mut missing = vec![
                "exact address and actual commute",
                "deposit and advance",
                "utilities and restrictions",
            ];
            if listing.rent_pesos.is_none() {
                missing.push("monthly rent and whether per person or unit");
            }
            if listing.availability_evidence.is_none() {
                missing.push("current availability");
            }
            Candidate {
                listing,
                location_keyword_match: listing.text.to_lowercase().contains(&location),
                budget_status: match (listing.rent_pesos, maximum_rent) {
                    (Some(rent), Some(maximum)) if rent > maximum => "over_budget",
                    (Some(_), Some(_)) => "within_budget_unverified",
                    _ => "unknown",
                },
                missing_information: missing,
                commute_verified: false,
                same_content_as: listings
                    .iter()
                    .filter(|other| {
                        other.id != listing.id && other.fingerprint == listing.fingerprint
                    })
                    .map(|other| other.id.as_str())
                    .collect(),
            }
        })
        .collect();
    candidates.sort_by_key(|c| (!c.location_keyword_match, c.budget_status == "over_budget"));
    candidates
}

pub fn inquiry_text(listing: &Listing, destination: &str) -> String {
    format!(
        "Hello po! Interested po ako sa listing ninyo: {}. Available pa po ba? Magkano po ang monthly rent (per person o buong unit), deposit/advance, at utilities? Ano po ang exact location at commute papuntang {}? May restrictions o viewing schedule po ba? Salamat!",
        listing.source, destination
    )
}
