use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
};

fn run(root: &std::path::Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_messenger-tasks"))
        .env("LOCALAPPDATA", root)
        .args(arguments)
        .output()
        .unwrap()
}

fn json(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

// Whole-system offline workflow: real CLI + SQLite + immutable approval, no browser/account.
#[test]
fn import_shortlist_draft_approval_cancel_and_restart_are_durable() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("listings.json");
    fs::write(&input, r#"[{"source":"https://www.facebook.com/groups/111/posts/222","text":"Location: Eastwood\nMonthly rent: PHP 8,000\nAvailability: ask owner","posted_at":"2 hours ago"}]"#).unwrap();
    let import = json(run(
        dir.path(),
        &["housing", "import", "--input", input.to_str().unwrap()],
    ));
    assert_eq!(import["result"]["inserted"], 1);
    let again = json(run(
        dir.path(),
        &["housing", "import", "--input", input.to_str().unwrap()],
    ));
    assert_eq!(again["result"]["unchanged"], 1);
    let shortlist = json(run(
        dir.path(),
        &["housing", "shortlist", "--max-rent", "9000"],
    ));
    assert_eq!(shortlist["candidates"][0]["listing"]["rent_pesos"], 8000);
    assert_eq!(shortlist["candidates"][0]["commute_verified"], false);
    let listing = shortlist["candidates"][0]["listing"]["id"]
        .as_str()
        .unwrap();
    let args = [
        "inquiry",
        "prepare",
        "--account-id",
        "111",
        "--search-id",
        "eastwood-demo",
        "--listing-id",
        listing,
        "--chat",
        "https://messenger.com/t/333",
    ];
    let draft = json(run(dir.path(), &args));
    let duplicate = json(run(dir.path(), &args));
    assert_eq!(draft["id"], duplicate["id"]);
    let id = draft["id"].as_str().unwrap();
    let fingerprint = draft["approval_fingerprint"].as_str().unwrap();
    let rejected = run(
        dir.path(),
        &["inquiry", "approve", "--id", id, "--fingerprint", "wrong"],
    );
    assert!(!rejected.status.success());
    let approved = json(run(
        dir.path(),
        &[
            "inquiry",
            "approve",
            "--id",
            id,
            "--fingerprint",
            fingerprint,
        ],
    ));
    assert_eq!(approved["status"], "approved");
    assert!(!String::from_utf8_lossy(&rejected.stderr).contains("Location: Eastwood"));
    let missing_confirmation = run(
        dir.path(),
        &["inquiry", "send", "--id", id, "--fingerprint", fingerprint],
    );
    assert!(!missing_confirmation.status.success());
    assert!(!String::from_utf8_lossy(&missing_confirmation.stderr).contains("browser.connect"));
    assert_eq!(
        json(run(dir.path(), &["inquiry", "cancel", "--id", id]))["status"],
        "cancelled"
    );
    assert_eq!(
        json(run(dir.path(), &["inquiry", "show", "--id", id]))["status"],
        "cancelled"
    );
    let no_retry = run(
        dir.path(),
        &[
            "inquiry",
            "send",
            "--id",
            id,
            "--fingerprint",
            fingerprint,
            "--confirm-send",
        ],
    );
    assert!(!no_retry.status.success());
    assert!(!String::from_utf8_lossy(&no_retry.stderr).contains("browser.connect"));
}

#[test]
fn collection_permission_and_untrusted_inputs_fail_before_browser() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        vec![
            "housing",
            "collect",
            "--source",
            "https://www.facebook.com/groups/111",
        ],
        vec![
            "housing",
            "collect",
            "--source",
            "https://evil.test/groups/111",
            "--acknowledge-platform-permission",
        ],
        vec![
            "housing",
            "collect",
            "--source",
            "https://www.facebook.com/groups/111",
            "--max-posts",
            "101",
            "--acknowledge-platform-permission",
        ],
        vec!["housing", "shortlist", "--location", ""],
    ] {
        let output = run(dir.path(), &args);
        assert!(!output.status.success());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("browser.connect"));
    }
}

#[test]
fn invalid_import_is_secret_safe_and_does_not_partially_persist() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("listings.json");
    fs::write(&input, r#"[{"source":"https://www.facebook.com/groups/1/posts/2","text":"PRIVATE_SENTINEL"},{"source":"https://evil.test/","text":"PRIVATE_SENTINEL"}]"#).unwrap();
    let output = run(
        dir.path(),
        &["housing", "import", "--input", input.to_str().unwrap()],
    );
    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("PRIVATE_SENTINEL"));
    let list = json(run(dir.path(), &["housing", "shortlist"]));
    assert_eq!(list["candidates"].as_array().unwrap().len(), 0);
}
