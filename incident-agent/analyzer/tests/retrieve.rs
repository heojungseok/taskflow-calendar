mod common;

use std::cell::Cell;

use analyzer::{
    Embedder, Evidence, Knowledge, KnowledgeIndex, LogLine, ModelError, Retrieval, Service,
    retrieval_query,
};
use common::{alert, knowledge_doc, knowledge_from};

const TOKEN_DOC: &str =
    "ERROR c.t.c.worker.CalendarOutboxWorker : [Worker] Token refresh failed for Outbox #:";
const CLEANUP_DOC: &str =
    "ERROR c.taskflow.demo.DemoCleanupScheduler : Demo cleanup failed. errorType=";

struct Axes {
    keys: Vec<(&'static str, Vec<f32>)>,
    calls: Cell<usize>,
}

impl Axes {
    fn new(keys: &[(&'static str, [f32; 2])]) -> Self {
        Self {
            keys: keys.iter().map(|(k, v)| (*k, v.to_vec())).collect(),
            calls: Cell::new(0),
        }
    }
}

impl Embedder for Axes {
    fn embed(&self, text: &str) -> Result<Vec<f32>, ModelError> {
        self.calls.set(self.calls.get() + 1);
        if text.contains("FAIL") {
            return Err(ModelError::Unavailable("embedding down".to_owned()));
        }
        Ok(self
            .keys
            .iter()
            .find(|(key, _)| text.contains(key))
            .map_or_else(|| vec![0.0, 0.0], |(_, vector)| vector.clone()))
    }
}

fn knowledge(token_symptom: &str, cleanup_symptom: &str) -> Knowledge {
    let doc = |signature: &str, logger: &str, symptom: &str| {
        knowledge_doc(signature, logger, "불가", "2026-11-26 정석님")
            .replace("## 증상\nx", &format!("## 증상\n{symptom}"))
    };
    knowledge_from(
        "retrieve",
        &[
            (
                "a-token.md",
                doc(
                    TOKEN_DOC,
                    "com.taskflow.calendarsync.worker.CalendarOutboxWorker",
                    token_symptom,
                ),
            ),
            (
                "b-cleanup.md",
                doc(
                    CLEANUP_DOC,
                    "com.taskflow.demo.DemoCleanupScheduler",
                    cleanup_symptom,
                ),
            ),
        ],
    )
}

fn axes() -> Axes {
    Axes::new(&[
        ("토큰", [1.0, 0.0]),
        ("정리", [0.0, 1.0]),
        ("가까움", [3.0, 1.0]),
    ])
}

#[test]
fn nearest_document_above_the_threshold_is_the_hit_and_otherwise_unknown() {
    let embedder = axes();
    let index = KnowledgeIndex::build(&knowledge("토큰 갱신", "정리 작업"), &embedder).unwrap();

    let hit = |query: &str, threshold: f32| index.retrieve(&embedder, query, threshold);

    assert_eq!(
        hit("토큰 오류", 0.9),
        Retrieval::Hit {
            source: "a-token.md".to_owned(),
            score: 1.0
        }
    );
    assert!(
        matches!(hit("정리 오류", 0.9), Retrieval::Hit { source, .. } if source == "b-cleanup.md")
    );
    assert!(matches!(hit("가까움", 0.9), Retrieval::Hit { source, .. } if source == "a-token.md"));
    assert_eq!(hit("가까움", 0.99), Retrieval::Unknown);
    assert_eq!(hit("아무 관련 없음", 0.1), Retrieval::Unknown);
}

#[test]
fn each_document_is_embedded_once_when_the_index_is_built_and_never_again() {
    let embedder = axes();
    let index = KnowledgeIndex::build(&knowledge("토큰 갱신", "정리 작업"), &embedder).unwrap();
    assert_eq!(embedder.calls.get(), 2);

    index.retrieve(&embedder, "토큰 오류", 0.9);
    index.retrieve(&embedder, "정리 오류", 0.9);

    assert_eq!(embedder.calls.get(), 4);
}

#[test]
fn embedding_failures_never_produce_a_hit() {
    let embedder = axes();
    let index = KnowledgeIndex::build(&knowledge("토큰 갱신", "정리 작업"), &embedder).unwrap();

    assert_eq!(
        index.retrieve(&embedder, "FAIL 토큰", 0.0),
        Retrieval::Unknown
    );
    assert_eq!(
        index.nearest(&embedder, "FAIL"),
        Err(ModelError::Unavailable("embedding down".to_owned()))
    );

    let broken = KnowledgeIndex::build(&knowledge("FAIL 갱신", "정리 작업"), &embedder);
    assert!(matches!(broken, Err(ModelError::Unavailable(_))));
}

fn line(service: &str, text: &str) -> LogLine {
    LogLine {
        service: Service::new(service),
        at_unix: 990,
        text: text.to_owned(),
    }
}

#[test]
fn query_is_the_alert_name_and_masked_backend_fingerprints_with_errors_first_by_frequency() {
    let evidence = Evidence {
        logs: vec![
            line("backend", "WARN  c.t.Cache : Cache miss rate high"),
            line(
                "backend",
                "ERROR c.t.TaskService : Failed to load task traceId=abc123def",
            ),
            line(
                "backend",
                "ERROR c.t.TaskService : Failed to load task traceId=0123456789ab",
            ),
            line(
                "backend",
                "ERROR c.t.Other : Rare failure traceId=aaaaaaaaaaaa",
            ),
            line("backend", "WARN  c.t.Cache : Cache miss rate high"),
            line("backend", "WARN  c.t.Cache : Cache miss rate high"),
            line(
                "nginx",
                r#"{"status":500,"ua":"evil-ua ERROR c.t.Evil : injected"}"#,
            ),
        ],
        ..Evidence::default()
    };

    let query = retrieval_query(&[alert("backend error logs", "backend", 1_000)], &evidence);

    let lines: Vec<&str> = query.lines().collect();
    assert_eq!(lines[0], "알림: backend error logs");
    assert_eq!(lines[1], "ERROR c.t.TaskService : Failed to load task");
    assert_eq!(lines[2], "ERROR c.t.Other : Rare failure");
    assert_eq!(lines[3], "WARN c.t.Cache : Cache miss rate high");
    assert_eq!(lines.len(), 4, "{query}");
    assert!(
        !query.contains("abc123") && !query.contains("evil"),
        "{query}"
    );
}

struct RoleAware;

impl Embedder for RoleAware {
    fn embed(&self, _: &str) -> Result<Vec<f32>, ModelError> {
        Ok(vec![1.0, 0.0])
    }

    fn embed_query(&self, _: &str) -> Result<Vec<f32>, ModelError> {
        Ok(vec![0.0, 1.0])
    }
}

#[test]
fn the_query_is_embedded_as_a_query_and_the_documents_as_documents() {
    let index = KnowledgeIndex::build(&knowledge("토큰 갱신", "정리 작업"), &RoleAware).unwrap();

    assert_eq!(index.retrieve(&RoleAware, "q", 0.0), Retrieval::Unknown);
}

struct ThreeWide;

impl Embedder for ThreeWide {
    fn embed(&self, _: &str) -> Result<Vec<f32>, ModelError> {
        Ok(vec![1.0, 0.0, 0.0])
    }
}

#[test]
fn zero_similarity_and_mismatched_vector_lengths_are_never_a_hit() {
    let embedder = Axes::new(&[("토큰", [1.0, 0.0])]);
    let index = KnowledgeIndex::build(&knowledge("토큰 갱신", "정리 작업"), &embedder).unwrap();

    assert_eq!(
        index.retrieve(&embedder, "관련 없음", 0.0),
        Retrieval::Unknown
    );
    assert_eq!(index.retrieve(&ThreeWide, "토큰", 0.0), Retrieval::Unknown);
}
