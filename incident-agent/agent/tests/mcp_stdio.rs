use std::io::Write;
use std::process::{Command, Stdio};

use contract::DiscordUserId;
use incident::{Incidents, Settings};
use serde_json::{Value, json};

fn prepared() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("agent.sqlite3");
    let settings = Settings {
        owner: DiscordUserId::try_from("1234567890".to_owned()).unwrap(),
        daily_limit: 20,
        restart_after_secs: 900,
        burst_restart_after_secs: 300,
        button_ttl_secs: 600,
        rollback_window_secs: 86_400,
        recurrence_window_secs: 1_800,
    };
    drop(Incidents::open(&db, settings).unwrap());
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute(
            "INSERT INTO incidents(opened_at, day, grounded, model_cause, analysis_note, summary) \
             VALUES (1764139122, 1, 1, '검색 null 처리 누락', '메모', '요약')",
            [],
        )
        .unwrap();
    for sub in ["knowledge", "drafts"] {
        std::fs::create_dir(dir.path().join(sub)).unwrap();
    }
    std::fs::write(dir.path().join("journal.tsv"), "").unwrap();
    dir
}

fn exchange(dir: &tempfile::TempDir, requests: &[Value]) -> (Vec<Value>, bool) {
    let path = |name: &str| dir.path().join(name).display().to_string();
    let mut child = Command::new(env!("CARGO_BIN_EXE_agent"))
        .arg("mcp")
        .env_clear()
        .env("AGENT_DB_PATH", path("agent.sqlite3"))
        .env("AGENT_KNOWLEDGE_DIR", path("knowledge"))
        .env("AGENT_DRAFTS_DIR", path("drafts"))
        .env("AGENT_DEPLOY_JOURNAL", path("journal.tsv"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for request in requests {
        writeln!(stdin, "{request}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let messages = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("not JSON: {line}")))
        .collect();
    (messages, output.status.success())
}

fn snapshot(dir: &tempfile::TempDir) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut pending = vec![dir.path().to_path_buf()];
    while let Some(path) = pending.pop() {
        for entry in std::fs::read_dir(path).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push((path.display().to_string(), std::fs::read(path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

fn call(id: u64, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}})
}

fn reply(messages: &[Value], id: u64) -> &Value {
    messages
        .iter()
        .find(|m| m["id"] == id)
        .unwrap_or_else(|| panic!("no reply for {id}: {messages:?}"))
}

fn handshake() -> Vec<Value> {
    vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-11-25","capabilities":{},
            "clientInfo":{"name":"test","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    ]
}

fn assert_four_read_only_tools(list: &Value) {
    let tools = list["result"]["tools"].as_array().unwrap();
    let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "deploy_journal_tail",
            "issue_bundle",
            "recent_issues",
            "search_knowledge"
        ]
    );
    assert!(
        tools
            .iter()
            .all(|t| t["annotations"]["readOnlyHint"] == true)
    );
}

fn text_of(messages: &[Value], id: u64) -> (bool, String) {
    let result = &reply(messages, id)["result"];
    let text = result["content"][0]["text"].as_str().unwrap().to_owned();
    (result["isError"] == true, text)
}

#[test]
fn the_mcp_subcommand_serves_four_read_only_tools_without_any_secret_in_its_environment() {
    let dir = prepared();
    let before = snapshot(&dir);
    let mut requests = handshake();
    requests.extend([
        call(3, "recent_issues", json!({})),
        call(4, "recent_issues", json!({"limit": 0})),
        call(5, "issue_bundle", json!({"id": 999})),
        call(6, "no_such_tool", json!({})),
        call(7, "issue_bundle", json!({"id": 1})),
        call(
            8,
            "search_knowledge",
            json!({"log_line": "ERROR c.t.Other : nothing"}),
        ),
        call(9, "deploy_journal_tail", json!({})),
    ]);

    let (messages, exited_cleanly) = exchange(&dir, &requests);

    assert!(exited_cleanly);
    assert!(before == snapshot(&dir), "the mcp process changed files");
    assert!(reply(&messages, 1)["result"]["capabilities"]["tools"].is_object());
    assert_four_read_only_tools(reply(&messages, 2));
    let (error, text) = text_of(&messages, 3);
    assert!(!error && text.contains("최근 사건 1건") && text.contains("검색 null 처리 누락"));
    for (id, expected) in [(4, "1~20"), (5, "사건 #999")] {
        let (error, text) = text_of(&messages, id);
        assert!(error && text.contains(expected), "{id}: {text}");
    }
    let unknown = reply(&messages, 6);
    assert!(unknown.get("error").is_some() || unknown["result"]["isError"] == true);
    for (id, expected) in [
        (7, "사건 #1"),
        (8, "일치하는 지식 문서가 없다"),
        (9, "배포 기록 마지막 0줄"),
    ] {
        let (error, text) = text_of(&messages, id);
        assert!(!error && text.contains(expected), "{id}: {text}");
    }
}
