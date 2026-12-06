use crate::scenario_expect::{Expectation, NO_DOCUMENT};
use crate::scenario_run::Actual;

pub(crate) const DOCUMENT_ITEM: &str = "문서";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Check {
    pub(crate) item: &'static str,
    pub(crate) expected: String,
    pub(crate) actual: String,
    pub(crate) ok: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Citations {
    pub(crate) right: usize,
    pub(crate) wrong: usize,
    pub(crate) missed: usize,
    pub(crate) correctly_none: usize,
}

fn joined<T>(items: &[T], name: impl Fn(&T) -> &'static str, separator: &str) -> String {
    if items.is_empty() {
        return "없음".to_owned();
    }
    items.iter().map(name).collect::<Vec<_>>().join(separator)
}

fn called(value: bool) -> String {
    if value { "부름" } else { "안 부름" }.to_owned()
}

pub(crate) fn judge(expect: &Expectation, actual: &Actual) -> Vec<Check> {
    let mut checks = vec![Check {
        item: DOCUMENT_ITEM,
        expected: expect.document.clone(),
        actual: actual.document.clone(),
        ok: expect.document == actual.document,
    }];
    if let Some(wanted) = expect.model_called {
        checks.push(Check {
            item: "모델 호출",
            expected: called(wanted),
            actual: called(actual.model_called),
            ok: wanted == actual.model_called,
        });
    }
    if let Some(allowed) = &expect.blame {
        checks.push(Check {
            item: "배포 탓",
            expected: joined(allowed, |b| b.as_str(), " 또는 "),
            actual: actual.blame.as_str().to_owned(),
            ok: allowed.contains(&actual.blame),
        });
    }
    if !expect.suspects_include.is_empty() {
        checks.push(Check {
            item: "코드가 고른 의심",
            expected: format!(
                "{} 포함",
                joined(&expect.suspects_include, |s| s.as_str(), ", ")
            ),
            actual: joined(&actual.suspects, |s| s.as_str(), ", "),
            ok: expect
                .suspects_include
                .iter()
                .all(|kind| actual.suspects.contains(kind)),
        });
    }
    if let Some(wanted) = expect.nature {
        checks.push(Check {
            item: "장애 성격",
            expected: wanted.as_str().to_owned(),
            actual: actual.nature.as_str().to_owned(),
            ok: wanted == actual.nature,
        });
    }
    checks
}

pub(crate) fn citations(pairs: &[(&Expectation, &Actual)]) -> Citations {
    let mut counted = Citations::default();
    for (expect, actual) in pairs {
        let (wanted, got) = (expect.document.as_str(), actual.document.as_str());
        match (wanted == NO_DOCUMENT, got == NO_DOCUMENT) {
            (true, true) => counted.correctly_none += 1,
            (true, false) => counted.wrong += 1,
            (false, true) => counted.missed += 1,
            (false, false) if wanted == got => counted.right += 1,
            (false, false) => counted.wrong += 1,
        }
    }
    counted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario_expect::{BlameKind, Kind, NatureKind, SuspectKind};

    fn expectation(document: &str) -> Expectation {
        Expectation {
            name: "s".to_owned(),
            kind: Kind::Repro,
            document: document.to_owned(),
            model_called: None,
            blame: None,
            suspects_include: Vec::new(),
            nature: None,
            known_gap: None,
            note: None,
        }
    }

    fn actual(document: &str) -> Actual {
        Actual {
            document: document.to_owned(),
            model_called: true,
            blame: BlameKind::NotDeploy,
            suspects: vec![SuspectKind::NewError],
            nature: NatureKind::Burst,
            action: None,
        }
    }

    #[test]
    fn only_the_asserted_items_are_checked_and_each_reports_expected_and_actual() {
        let mut expect = expectation("a.md");
        expect.model_called = Some(false);
        expect.blame = Some(vec![BlameKind::Certain, BlameKind::NotDeploy]);
        expect.suspects_include = vec![SuspectKind::NewError, SuspectKind::RelatedCommit];
        expect.nature = Some(NatureKind::Burst);

        let checks = judge(&expect, &actual("a.md"));

        let by = |item: &str| checks.iter().find(|c| c.item == item).unwrap();
        assert_eq!(checks.len(), 5);
        assert!(by("문서").ok);
        assert!(!by("모델 호출").ok);
        assert_eq!(
            (
                by("모델 호출").expected.as_str(),
                by("모델 호출").actual.as_str()
            ),
            ("안 부름", "부름")
        );
        assert!(by("배포 탓").ok);
        assert!(!by("코드가 고른 의심").ok);
        assert_eq!(
            by("코드가 고른 의심").expected,
            "new_error, related_commit 포함"
        );
        assert!(by("장애 성격").ok);
        assert_eq!(judge(&expectation("none"), &actual("none")).len(), 1);
    }

    #[test]
    fn citations_count_right_wrong_missed_and_correctly_silent_answers() {
        let (a, none) = (expectation("a.md"), expectation("none"));
        let (hit, other, silent) = (actual("a.md"), actual("b.md"), actual("none"));

        let counted = citations(&[
            (&a, &hit),
            (&a, &other),
            (&a, &silent),
            (&none, &silent),
            (&none, &other),
        ]);

        assert_eq!(
            counted,
            Citations {
                right: 1,
                wrong: 2,
                missed: 1,
                correctly_none: 1
            }
        );
    }
}
