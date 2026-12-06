use std::cell::Cell;

use analyzer::{Blame, Knowledge, Model, ModelError, Nature, Suspect, triage};

use crate::run::{At, Fixed};
use crate::scenario_expect::{BlameKind, NO_DOCUMENT, NatureKind, SuspectKind};
use crate::scenarios::Scenario;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Actual {
    pub(crate) document: String,
    pub(crate) model_called: bool,
    pub(crate) blame: BlameKind,
    pub(crate) suspects: Vec<SuspectKind>,
    pub(crate) nature: NatureKind,
    pub(crate) action: Option<String>,
}

#[derive(Default)]
struct Probe {
    called: Cell<bool>,
}

impl Model for Probe {
    fn explain(&self, _: &str) -> Result<String, ModelError> {
        self.called.set(true);
        Err(ModelError::Unavailable(
            "scenario runs do not call a model".to_owned(),
        ))
    }
}

pub(crate) fn run(scenario: &Scenario, knowledge: &Knowledge) -> Actual {
    let probe = Probe::default();
    let report = triage(
        &scenario.alerts(),
        knowledge,
        &Fixed(scenario.evidence.clone()),
        &At(scenario.now),
        &probe,
    )
    .remove(0);
    let (document, action) = match &report.known_incident {
        Some(known) => (known.source.clone(), Some(known.action.clone())),
        None => (NO_DOCUMENT.to_owned(), None),
    };
    Actual {
        document,
        model_called: probe.called.get(),
        blame: blame_kind(&report.blame),
        suspects: suspect_kinds(&report.suspects),
        nature: nature_kind(report.nature),
        action,
    }
}

fn blame_kind(blame: &Blame) -> BlameKind {
    match blame {
        Blame::Certain => BlameKind::Certain,
        Blame::Ambiguous { .. } => BlameKind::Ambiguous,
        Blame::NotDeploy => BlameKind::NotDeploy,
        Blame::Pending { .. } => BlameKind::Pending,
    }
}

fn nature_kind(nature: Nature) -> NatureKind {
    match nature {
        Nature::Burst => NatureKind::Burst,
        Nature::Periodic => NatureKind::Periodic,
        Nature::Unknown => NatureKind::Unknown,
    }
}

fn suspect_kinds(suspects: &[Suspect]) -> Vec<SuspectKind> {
    let mut kinds = Vec::new();
    for suspect in suspects {
        let kind = match suspect {
            Suspect::NewError { .. } => SuspectKind::NewError,
            Suspect::IncreasedError { .. } => SuspectKind::IncreasedError,
            Suspect::NewWarning { .. } => SuspectKind::NewWarning,
            Suspect::IncreasedWarning { .. } => SuspectKind::IncreasedWarning,
            Suspect::FirstChangedMetric { .. } => SuspectKind::FirstChangedMetric,
            Suspect::RelatedCommit { .. } => SuspectKind::RelatedCommit,
        };
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

#[cfg(test)]
mod tests {
    use analyzer::{Evidence, LogLine, Service};

    use super::*;
    use crate::retrieval::repository_knowledge;
    use crate::score::Expect;

    fn scenario(name: &str, logs: &[&str]) -> Scenario {
        Scenario {
            name: name.to_owned(),
            alert: "backend error logs".to_owned(),
            alert_at: 1_000,
            service: Service::new("backend"),
            now: 1_100,
            evidence: Evidence {
                logs: logs
                    .iter()
                    .map(|text| LogLine {
                        service: Service::new("backend"),
                        at_unix: 1_050,
                        text: (*text).to_owned(),
                    })
                    .collect(),
                ..Evidence::default()
            },
            expect: Expect::Unknown,
            suspect: None,
            known_gap: None,
        }
    }

    const SCHEMA_MISSING: &str = "ERROR c.t.a.s.TaskSearchEmbeddingStore : Task search embedding schema missing. Run the deployment migration first.";
    const POOL_EXHAUSTED: &str = "ERROR o.a.c.c.C.[.[.[.[dispatcherServlet] : Servlet.service() for servlet [dispatcherServlet] in context with path [] threw exception | java.sql.SQLTransientConnectionException: HikariPool-1 - Connection is not available | at com.zaxxer.hikari.pool.HikariPool.createTimeoutException(HikariPool.java:714)";

    #[test]
    fn an_operation_document_answers_without_calling_the_model_and_quotes_its_action() {
        let knowledge = repository_knowledge().unwrap();

        let actual = run(&scenario("schema", &[SCHEMA_MISSING]), &knowledge);

        assert_eq!(actual.document, "task-search-embedding-schema-missing.md");
        assert!(!actual.model_called);
        assert!(actual.action.is_some_and(|text| text.contains("migration")));
    }

    #[test]
    fn a_repro_document_is_attached_but_the_model_is_still_called() {
        let knowledge = repository_knowledge().unwrap();

        let actual = run(&scenario("pool", &[POOL_EXHAUSTED]), &knowledge);

        assert_eq!(actual.document, "db-connection-pool-exhausted.md");
        assert!(actual.model_called);
    }

    #[test]
    fn without_a_matching_document_the_result_says_none_and_has_no_action() {
        let knowledge = repository_knowledge().unwrap();

        let actual = run(
            &scenario("other", &["ERROR c.t.Other : nothing known here"]),
            &knowledge,
        );

        assert_eq!(actual.document, "none");
        assert_eq!(actual.action, None);
    }
}
