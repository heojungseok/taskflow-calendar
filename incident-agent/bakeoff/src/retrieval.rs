use std::fs;
use std::path::Path;

use analyzer::{
    Embedder, Evidence, Knowledge, KnowledgeIndex, Model, ModelError, Nearest, load_knowledge,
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
    let evidence: Evidence = case.evidence.clone();
    let mut reports = triage(
        &case.alerts,
        knowledge,
        &Fixed(evidence),
        &At(case.now),
        &NoModel,
    );
    reports.remove(0).known_incident.map(|known| known.source)
}

pub(crate) fn repository_knowledge() -> Result<Knowledge, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let staging = std::env::temp_dir().join(format!("bakeoff-knowledge-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    for dir in ["knowledge", "knowledge-drafts"] {
        let entries = fs::read_dir(root.join(dir)).map_err(|error| format!("{dir}: {error}"))?;
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "md") {
                continue;
            }
            let text = fs::read_to_string(&path).map_err(|error| error.to_string())?;
            let confirmed = text.replace("확정: 대기", "확정: 2000-01-01 평가");
            fs::write(staging.join(entry.file_name()), confirmed)
                .map_err(|error| error.to_string())?;
        }
    }
    let (knowledge, issues) = load_knowledge(&staging);
    let _ = fs::remove_dir_all(&staging);
    match issues.first() {
        Some(issue) => Err(format!("{}: {}", issue.file, issue.reason)),
        None => Ok(knowledge),
    }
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
        build(&scenarios)
    }

    #[test]
    fn report_counts_exact_matching_on_the_recorded_cases_and_their_variants() {
        let cases = cases();
        let knowledge = repository_knowledge().unwrap();

        let observed = observe(&ExceptionNames, &knowledge, &cases).unwrap();
        let report = render("fake", &cases, &observed);

        assert_eq!(cases.len(), 27);
        assert!(
            report.contains("| 정확 일치 | 5 | 3 | 0 | 2 | 7 | 7 | 0 | 0.0% |"),
            "{report}"
        );
        assert!(
            report.contains("| 정확 일치 | 15 | 12 | 0 | 3 | 0 | 0 | 0 | 0.0% |"),
            "{report}"
        );
        assert!(
            report.contains("| db-down · 스택 제거 | 변형 |"),
            "{report}"
        );
    }
}
