use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Deserialize, Serialize)]
pub struct Message {
    pub text: String,
    #[serde(default)]
    pub sender: Option<String>,
    pub source: String,
}

#[derive(Serialize)]
pub struct Candidate<'a> {
    pub status: &'static str,
    pub evidence: &'a str,
    pub sender: &'a Option<String>,
    pub source: &'a str,
    pub deadline_hint: Option<&'a str>,
    pub assignment: &'static str,
}

pub fn print_report(messages: &[Message]) -> Result<()> {
    let candidates = extract_candidates(messages);
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "kind": "task_candidates", "requires_review": true,
            "coverage": "Rendered rows lang sa live scan; hindi buong history.",
            "messages_examined": messages.len(), "tasks": candidates
        }))?
    );
    Ok(())
}

pub fn extract_candidates(messages: &[Message]) -> Vec<Candidate<'_>> {
    let mut seen = HashSet::new();
    messages
        .iter()
        .filter(|m| is_task_candidate(&m.text))
        .filter(|m| seen.insert((&m.source, &m.text)))
        .map(|m| Candidate {
            status: "candidate",
            evidence: &m.text,
            sender: &m.sender,
            source: &m.source,
            deadline_hint: explicit_deadline(&m.text),
            assignment: "unverified",
        })
        .collect()
}

fn is_task_candidate(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.split(|c: char| !c.is_alphanumeric()).any(|word| {
        matches!(
            word,
            "task"
                | "todo"
                | "deadline"
                | "due"
                | "submit"
                | "ipasa"
                | "paki"
                | "pakisend"
                | "pakigawa"
                | "pakipasa"
                | "assignment"
                | "deliverable"
                | "reminder"
        )
    })
}

fn explicit_deadline(text: &str) -> Option<&str> {
    text.lines().find(|line| {
        line.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| matches!(word, "deadline" | "due"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_taglish_and_retains_evidence_without_inventing_assignment() {
        let messages = vec![Message {
            text: "Pakisend ang report. Due Friday 5pm".into(),
            sender: None,
            source: "chat:1".into(),
        }];
        let tasks = extract_candidates(&messages);
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].assignment, "unverified");
        assert!(tasks[0].deadline_hint.unwrap().contains("Friday"));
        assert!(tasks[0].sender.is_none());
    }

    #[test]
    fn ignores_substrings_and_deduplicates_within_thread() {
        let message = || Message {
            text: "Please submit report".into(),
            sender: None,
            source: "chat:1".into(),
        };
        assert!(!is_task_candidate("submitting hello taskbar"));
        assert_eq!(extract_candidates(&[message(), message()]).len(), 1);
        assert_eq!(explicit_deadline("Ipasa bukas"), None);
    }
}
