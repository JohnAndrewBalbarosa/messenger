use std::process::Command;

#[test]
fn discovery_commands_are_available_and_validate_before_browser_access() {
    for command in ["chats", "search", "history"] {
        let result = Command::new(env!("CARGO_BIN_EXE_messenger-tasks"))
            .args([command, "--help"])
            .output()
            .unwrap();
        assert!(result.status.success());
    }
    for args in [
        vec!["chats", "--limit", "0"],
        vec!["chats", "--limit", "101"],
        vec!["search", "--query", "   "],
        vec!["search", "--query", "a\nb"],
        vec!["search", "--query", "CS Expo", "--open-result", "0"],
        vec!["history", "--chat", "https://evil.test/t/1"],
        vec![
            "history",
            "--chat",
            "https://www.facebook.com/messages/t/1",
            "--max-messages",
            "1001",
        ],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_messenger-tasks"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2));
        assert!(!String::from_utf8_lossy(&result.stderr).contains("browser.connect"));
    }
}

#[test]
fn message_send_validates_arguments_before_browser_access() {
    let help = Command::new(env!("CARGO_BIN_EXE_messenger-tasks"))
        .args(["message", "send", "--help"])
        .output()
        .unwrap();
    assert!(help.status.success());
    let chat = "https://www.facebook.com/messages/t/1";
    for args in [
        vec!["message", "send", "--account-id", "1", "--chat", chat],
        vec![
            "message",
            "send",
            "--account-id",
            "1",
            "--chat",
            "https://evil.test/t/1",
            "--text",
            "hi",
        ],
        vec![
            "message",
            "send",
            "--account-id",
            "1",
            "--chat",
            chat,
            "--text",
            "hi",
            "--text-file",
            "x.txt",
        ],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_messenger-tasks"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2));
        assert!(!String::from_utf8_lossy(&result.stderr).contains("browser.connect"));
    }
}

#[test]
fn offline_analysis_runs_end_to_end() {
    let result = Command::new(env!("CARGO_BIN_EXE_messenger-tasks"))
        .args(["analyze", "--input", "tests/fixtures/messages.json"])
        .output()
        .unwrap();
    assert!(result.status.success());
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(report["messages_examined"], 4);
    assert_eq!(report["requires_review"], true);
    let logs = String::from_utf8(result.stderr).unwrap();
    assert!(logs.contains("command.finished"));
    assert!(!logs.contains("Pakisend"));
}

#[test]
fn malformed_input_fails_without_echoing_private_content() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), "PRIVATE_SECRET invalid json").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_messenger-tasks"))
        .args(["analyze", "--input"])
        .arg(file.path())
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(!String::from_utf8_lossy(&result.stderr).contains("PRIVATE_SECRET"));
}
