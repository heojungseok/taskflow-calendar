mod common;

use std::path::Path;

use analyzer::{Evidence, Knowledge, LogLine, Service, load_knowledge, triage};
use common::{FixedClock, FixedEvidence, ScriptedModel, alert, knowledge_dir};
use serde_json::Value;

const CONFIRMED: &str = "확정: 2026-12-06 정석님";

fn manifest(path: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn confirmed_repository_knowledge() -> Knowledge {
    let docs: Vec<(String, String)> = std::fs::read_dir(manifest("../knowledge"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, text.replace("확정: 대기", CONFIRMED))
        })
        .collect();
    let docs: Vec<(&str, String)> = docs.iter().map(|(n, t)| (n.as_str(), t.clone())).collect();
    let (knowledge, issues) = load_knowledge(&knowledge_dir("repro", &docs));
    assert!(issues.is_empty(), "{issues:?}");
    knowledge
}

fn recorded_logs(case: &str) -> Evidence {
    let path = manifest(&format!("../bakeoff/cases/{case}.json"));
    let value: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let logs = value["logs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| LogLine {
            service: Service::new(line["service"].as_str().unwrap()),
            at_unix: line["at_unix"].as_u64().unwrap(),
            text: line["text"].as_str().unwrap().to_owned(),
        })
        .collect();
    Evidence {
        logs,
        ..Evidence::default()
    }
}

fn known_source(knowledge: &Knowledge, case: &str) -> Option<String> {
    let reports = triage(
        &[alert("backend error logs", "backend", 1_000)],
        knowledge,
        &FixedEvidence(recorded_logs(case)),
        &FixedClock(1_100),
        &ScriptedModel::unknown(),
    );
    reports[0].known_incident.as_ref().map(|k| k.source.clone())
}

#[test]
fn each_reproduced_failure_matches_only_its_own_document() {
    let knowledge = confirmed_repository_knowledge();

    for (case, document) in [
        ("db-down", "db-connection-refused.md"),
        ("db-lock-pool-exhausted", "db-connection-pool-exhausted.md"),
        ("deploy-sort-npe", "unexpected-null-pointer.md"),
    ] {
        assert_eq!(
            known_source(&knowledge, case).as_deref(),
            Some(document),
            "{case}"
        );
    }
}

#[test]
fn reproduced_cases_without_a_document_match_nothing() {
    let knowledge = confirmed_repository_knowledge();

    for case in ["backend-down", "demo-traffic-spike"] {
        assert_eq!(known_source(&knowledge, case), None, "{case}");
    }
}
