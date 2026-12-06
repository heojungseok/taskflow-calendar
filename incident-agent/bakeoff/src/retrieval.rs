use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use analyzer::{
    Embedder, Knowledge, KnowledgeIndex, Model, ModelError, Nearest, load_knowledge,
    retrieval_query, triage,
};

use crate::eval_cases::EvalCase;
use crate::run::{At, Fixed};

pub(crate) struct Observation {
    pub(crate) exact: Option<String>,
    pub(crate) nearest: Option<Nearest>,
}

struct NoModel;

impl Model for NoModel {
    fn explain(&self, _: &str) -> Result<String, ModelError> {
        Err(ModelError::Unavailable("not used".to_owned()))
    }
}

pub(crate) fn observe(
    embedder: &impl Embedder,
    knowledge: &Knowledge,
    cases: &[EvalCase],
) -> Result<Vec<Observation>, ModelError> {
    let index = KnowledgeIndex::build(knowledge, embedder)?;
    cases
        .iter()
        .map(|case| {
            let exact = exact_source(knowledge, case);
            let query = retrieval_query(&case.alerts, &case.evidence);
            Ok(Observation {
                exact,
                nearest: index.nearest(embedder, &query)?,
            })
        })
        .collect()
}

fn exact_source(knowledge: &Knowledge, case: &EvalCase) -> Option<String> {
    triage(
        &case.alerts,
        knowledge,
        &Fixed(case.evidence.clone()),
        &At(case.now),
        &NoModel,
    )
    .into_iter()
    .find_map(|report| report.known_incident)
    .map(|known| known.source)
}

pub(crate) fn repository_knowledge() -> Result<Knowledge, String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let staging = std::env::temp_dir().join(format!(
        "bakeoff-knowledge-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir(&staging).map_err(|error| error.to_string())?;
    let loaded = stage_documents(&staging).map(|()| load_knowledge(&staging));
    let _ = fs::remove_dir_all(&staging);
    let (knowledge, issues) = loaded?;
    match issues.first() {
        Some(issue) => Err(format!("{}: {}", issue.file, issue.reason)),
        None => Ok(knowledge),
    }
}

fn stage_documents(staging: &Path) -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for dir in ["knowledge", "knowledge-drafts"] {
        let entries = fs::read_dir(root.join(dir)).map_err(|error| format!("{dir}: {error}"))?;
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "md") {
                continue;
            }
            let target = staging.join(entry.file_name());
            if target.exists() {
                return Err(format!(
                    "같은 이름의 문서가 둘 있음: {:?}",
                    entry.file_name()
                ));
            }
            let text = fs::read_to_string(&path).map_err(|error| error.to_string())?;
            let confirmed = text.replace("확정: 대기", "확정: 2000-01-01 평가");
            fs::write(target, confirmed).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::eval_cases::build;
    use crate::retrieval_report::render;
    use crate::scenarios::all;

    const NAMES: [&str; 3] = [
        "ConnectException",
        "SQLTransientConnectionException",
        "NullPointerException",
    ];

    struct ExceptionNames;

    impl Embedder for ExceptionNames {
        fn embed(&self, text: &str) -> Result<Vec<f32>, ModelError> {
            Ok(NAMES
                .iter()
                .map(|name| text.matches(name).count() as f32)
                .collect())
        }
    }

    fn cases() -> Vec<EvalCase> {
        let mut scenarios = all();
        scenarios.extend(crate::cases::load(Path::new(crate::cases::CASES_DIR)).unwrap());
        build(&scenarios).unwrap()
    }

    #[test]
    fn report_counts_exact_matching_on_the_recorded_cases_and_their_variants() {
        let cases = cases();
        let knowledge = repository_knowledge().unwrap();

        let observed = observe(&ExceptionNames, &knowledge, &cases).unwrap();
        let report = render("fake", &cases, &observed);

        assert_eq!(cases.len(), 18);
        let sections: Vec<&str> = report.split("\n## ").collect();
        let exact_row = |kind: &str| {
            let section = sections.iter().find(|s| s.starts_with(kind)).unwrap();
            section
                .lines()
                .find(|l| l.starts_with("| 정확 일치"))
                .unwrap()
        };
        assert_eq!(
            exact_row("요약: 재현"),
            "| 정확 일치 | 3 | 3 | 0 | 0 | 2 | 2 | 0 | 0.0% |"
        );
        assert_eq!(
            exact_row("요약: 합성"),
            "| 정확 일치 | 2 | 0 | 0 | 2 | 5 | 5 | 0 | 0.0% |"
        );
        assert_eq!(
            exact_row("요약: 변형"),
            "| 정확 일치 | 6 | 3 | 0 | 3 | 0 | 0 | 0 | 0.0% |"
        );
        assert!(
            report.contains("| db-down · 스택 제거 | 변형 |"),
            "{report}"
        );
    }
}
