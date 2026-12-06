mod common;

use std::cell::Cell;

use analyzer::{Embedder, Knowledge, KnowledgeIndex, ModelError, Retrieval};
use common::{knowledge_doc, knowledge_from};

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
        ("FAIL", [1.0, 1.0]),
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
