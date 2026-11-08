use std::time::{SystemTime, UNIX_EPOCH};

#[track_caller]
pub fn emit(event: &str, outcome: &str) {
    write_record(event, outcome, None);
}

#[track_caller]
pub fn emit_workflow(event: &str, outcome: &str, identity: &str) {
    // Only non-reversible workflow identities enter diagnostics, never recipients or payloads.
    let identity = (identity.len() == 64 && identity.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some(identity);
    write_record(event, outcome, identity);
}

#[track_caller]
fn write_record(event: &str, outcome: &str, identity: Option<&str>) {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    eprintln!(
        "{}",
        serde_json::json!({
            "timestamp": timestamp, "severity": match outcome { "failure" => "error", "uncertain" => "warning", _ => "info" },
            "component": "messenger-tasks", "operation": event, "event": event,
            "correlation_id": format!("process-{}", std::process::id()),
            "code_version": env!("CARGO_PKG_VERSION"), "outcome": outcome,
            "workflow_id": identity,
            "source": std::panic::Location::caller().to_string()
        })
    );
}
