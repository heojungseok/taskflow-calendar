mod common;

use std::path::{Path, PathBuf};

use analyzer::{Evidence, Knowledge, LogLine, Service, load_knowledge, triage};
use common::{FixedClock, FixedEvidence, ScriptedModel, alert, knowledge_dir};
use serde_json::Value;

const CONFIRMED: &str = "확정: 2026-12-06 정석님";

fn manifest(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn confirmed_documents() -> Vec<(String, String)> {
    ["../knowledge", "../knowledge-drafts"]
        .into_iter()
        .flat_map(|dir| std::fs::read_dir(manifest(dir)).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, text.replace("확정: 대기", CONFIRMED))
        })
        .collect()
}

fn knowledge_of(documents: &[(String, String)]) -> Knowledge {
    let docs: Vec<(&str, String)> = documents
        .iter()
        .map(|(name, text)| (name.as_str(), text.clone()))
        .collect();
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

fn known_source(knowledge: &Knowledge, evidence: Evidence) -> Option<String> {
    let reports = triage(
        &[alert("backend error logs", "backend", 1_000)],
        knowledge,
        &FixedEvidence(evidence),
        &FixedClock(1_100),
        &ScriptedModel::unknown(),
    );
    reports[0].known_incident.as_ref().map(|k| k.source.clone())
}

fn error_line(text: &str) -> Evidence {
    Evidence {
        logs: vec![LogLine {
            service: Service::new("backend"),
            at_unix: 990,
            text: text.to_owned(),
        }],
        ..Evidence::default()
    }
}

#[test]
fn each_reproduced_failure_matches_its_own_document_and_no_other() {
    let documents = confirmed_documents();
    let cases = [
        ("db-down", "db-connection-refused.md"),
        ("db-lock-pool-exhausted", "db-connection-pool-exhausted.md"),
        ("deploy-sort-npe", "unexpected-null-pointer.md"),
    ];

    for (case, own) in cases {
        for (name, text) in &documents {
            let alone = knowledge_of(&[(name.clone(), text.clone())]);
            let matched = known_source(&alone, recorded_logs(case));

            let expected = (name == own).then_some(name.clone());
            assert_eq!(matched, expected, "{case} against {name}");
        }
    }
}

#[test]
fn error_lines_with_other_exceptions_match_none_of_the_reproduced_documents() {
    let knowledge = knowledge_of(&confirmed_documents());

    for text in [
        "ERROR c.t.common.GlobalExceptionHandler : Unexpected error traceId=a1 | java.lang.IllegalStateException: boom | at com.taskflow.Foo.bar(Foo.java:1)",
        "ERROR o.a.c.c.C.[.[.[.[dispatcherServlet] : Servlet.service() for servlet [dispatcherServlet] in context with path [] threw exception | java.lang.IllegalArgumentException: bad | at com.taskflow.Foo.bar(Foo.java:1)",
    ] {
        assert_eq!(known_source(&knowledge, error_line(text)), None, "{text}");
    }
}
