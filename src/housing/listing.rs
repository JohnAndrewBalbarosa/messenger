use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ListingInput {
    pub source: String,
    pub text: String,
    #[serde(default)]
    pub posted_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Listing {
    pub id: String,
    pub source: String,
    pub text: String,
    pub posted_at: Option<String>,
    pub fingerprint: String,
    pub rent_pesos: Option<u64>,
    pub location_evidence: Option<String>,
    pub availability_evidence: Option<String>,
}

impl ListingInput {
    pub fn validate(&self) -> Result<String> {
        ensure!(
            !self.text.trim().is_empty() && self.text.len() <= 16_000,
            "Kailangan ang bounded listing text."
        );
        ensure!(
            self.posted_at.as_ref().is_none_or(|s| s.len() <= 120),
            "Sobrang haba ng post date."
        );
        canonical_source(&self.source)
    }
}

// Mental model: stable source URL identifies the post; content edits create a new version, not a new post.
pub fn canonical_source(input: &str) -> Result<String> {
    let mut url = facebook_url(input)?;
    let path = url.path().trim_end_matches('/');
    let parts: Vec<_> = path.split('/').filter(|s| !s.is_empty()).collect();
    let valid = match parts.as_slice() {
        ["groups", group, "posts" | "permalink", post] => valid_id(group) && valid_id(post),
        [owner, "posts", post] => valid_id(owner) && valid_id(post),
        ["story.php" | "permalink.php"] => url
            .query_pairs()
            .any(|(k, v)| k == "story_fbid" && valid_id(&v)),
        _ => false,
    };
    ensure!(
        valid,
        "Kailangan ang exact supported Facebook post permalink; walang fabricated post identity."
    );
    let stable_query = if parts.len() == 1 {
        let pairs: Vec<_> = url
            .query_pairs()
            .filter(|(k, _)| k == "story_fbid" || k == "id")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        ensure!(
            pairs.iter().filter(|(k, _)| k == "story_fbid").count() == 1,
            "Ambiguous post identity."
        );
        Some(pairs)
    } else {
        None
    };
    url.set_host(Some("www.facebook.com"))?;
    url.set_fragment(None);
    url.set_query(None);
    let trimmed = url
        .path()
        .trim_end_matches('/')
        .replace("/permalink/", "/posts/");
    url.set_path(&trimmed);
    if let Some(mut pairs) = stable_query {
        url.set_path("/story.php");
        pairs.sort();
        url.query_pairs_mut().extend_pairs(pairs);
    }
    Ok(url.to_string())
}

pub fn collection_source(input: &str) -> Result<String> {
    if let Ok(post) = canonical_source(input) {
        return Ok(post);
    }
    let mut url = facebook_url(input)?;
    let parts: Vec<_> = url.path().trim_matches('/').split('/').collect();
    ensure!(
        matches!(parts.as_slice(), ["groups", id] if valid_id(id))
            && url.query().is_none()
            && url.fragment().is_none(),
        "Group URL o exact post permalink lang ang supported collection source."
    );
    url.set_host(Some("www.facebook.com"))?;
    let trimmed = url.path().trim_end_matches('/').to_owned();
    url.set_path(&trimmed);
    Ok(url.to_string())
}

fn facebook_url(input: &str) -> Result<Url> {
    ensure!(input.len() <= 2048, "Sobrang haba ng source URL.");
    let url = Url::parse(input).map_err(|_| anyhow::anyhow!("Invalid Facebook source URL."))?;
    ensure!(
        url.scheme() == "https"
            && matches!(url.host_str(), Some("facebook.com" | "www.facebook.com"))
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none(),
        "HTTPS Facebook URL lang, walang credentials o custom port."
    );
    Ok(url)
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub fn field_evidence(text: &str, labels: &[&str]) -> Option<String> {
    text.lines()
        .find(|line| {
            labels
                .iter()
                .any(|label| line.to_lowercase().trim_start().starts_with(label))
        })
        .map(|s| s.chars().take(400).collect())
}

pub fn monthly_rent(text: &str) -> Option<u64> {
    let line = field_evidence(text, &["monthly rent:", "rent per month:"])?;
    let amount = line
        .split_once(':')?
        .1
        .trim()
        .trim_start_matches('₱')
        .trim_start_matches("PHP")
        .trim();
    let normalized = amount.replace(',', "");
    if normalized.is_empty() || !normalized.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    normalized.parse().ok().filter(|v| *v > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_ignores_tracking_but_preserves_distinct_posts() {
        assert_eq!(
            canonical_source("https://facebook.com/groups/123/posts/456/?ref=share#x").unwrap(),
            "https://www.facebook.com/groups/123/posts/456"
        );
        assert!(canonical_source("https://www.facebook.com/groups/123").is_err());
        assert!(canonical_source("https://facebook.com.evil/groups/1/posts/2").is_err());
        assert!(collection_source("https://www.facebook.com/groups/123").is_ok());
        assert_eq!(
            canonical_source("https://www.facebook.com/groups/123/permalink/456/").unwrap(),
            canonical_source("https://www.facebook.com/groups/123/posts/456").unwrap()
        );
        assert_eq!(
            collection_source("https://www.facebook.com/groups/123/").unwrap(),
            collection_source("https://www.facebook.com/groups/123").unwrap()
        );
    }

    #[test]
    fn never_guesses_rent_from_deposits_ranges_or_relative_dates() {
        assert_eq!(monthly_rent("Deposit: 8000\nRent: negotiable"), None);
        assert_eq!(monthly_rent("Monthly rent: PHP 8,000"), Some(8000));
        assert_eq!(monthly_rent("Monthly rent: 8000-9000"), None);
        assert_eq!(monthly_rent("Monthly rent: 8000 per head"), None);
    }
}
