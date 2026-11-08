use sha2::{Digest, Sha256};

// Length-prefixed components prevent ambiguous concatenation; version the identity contract.
pub fn fingerprint(parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    hash.update(b"messenger-workflows:v1");
    for part in parts {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn normalized_content(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_is_stable_and_components_are_unambiguous() {
        assert_eq!(fingerprint(&["abc"]).len(), 64);
        assert_eq!(fingerprint(&["abc"]), fingerprint(&["abc"]));
        assert_ne!(fingerprint(&["ab", "c"]), fingerprint(&["a", "bc"]));
        assert_eq!(normalized_content("one\n two"), "one two");
    }
}
