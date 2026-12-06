use analyzer::Knowledge;

use crate::scenario_expect::Expectation;
use crate::scenario_judge::{Check, DOCUMENT_ITEM, judge};
use crate::scenario_run::{Actual, run};
use crate::scenarios::Scenario;

pub(crate) struct Row {
    pub(crate) expect: Expectation,
    pub(crate) actual: Actual,
    pub(crate) checks: Vec<Check>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    Passed,
    Failed,
    KnownGap,
    GapClosed,
}

impl Status {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Passed => "통과",
            Self::Failed => "실패",
            Self::KnownGap => "알려진 한계",
            Self::GapClosed => "한계 해소",
        }
    }
}

impl Row {
    pub(crate) fn status(&self) -> Status {
        let matched = self.checks.iter().all(|check| check.ok);
        let only_document_failed = self
            .checks
            .iter()
            .all(|check| check.ok || check.item == DOCUMENT_ITEM);
        match (matched, self.expect.known_gap.is_some()) {
            (true, false) => Status::Passed,
            (true, true) => Status::GapClosed,
            (false, true) if only_document_failed => Status::KnownGap,
            (false, _) => Status::Failed,
        }
    }
}

pub(crate) fn problems(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .filter_map(|row| match row.status() {
            Status::GapClosed => Some(format!(
                "{}: 알려진 한계가 해소됐다. 기대 파일에서 known_gap을 지운다",
                row.expect.name
            )),
            Status::Failed => Some(format!("{}: 기대와 다르다", row.expect.name)),
            Status::Passed | Status::KnownGap => None,
        })
        .collect()
}

fn first_duplicate<'a>(names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut seen = Vec::new();
    names.into_iter().find(|name| {
        let duplicate = seen.contains(name);
        seen.push(*name);
        duplicate
    })
}

pub(crate) fn evaluate(
    scenarios: &[Scenario],
    expectations: &[Expectation],
    knowledge: &Knowledge,
) -> Result<Vec<Row>, String> {
    if let Some(name) = first_duplicate(scenarios.iter().map(|s| s.name.as_str())) {
        return Err(format!("{name}: 시나리오 이름이 중복됨"));
    }
    if let Some(scenario) = scenarios
        .iter()
        .find(|s| !expectations.iter().any(|e| e.name == s.name))
    {
        return Err(format!("기대가 없는 시나리오: {}", scenario.name));
    }
    if let Some(expect) = expectations
        .iter()
        .find(|e| !scenarios.iter().any(|s| s.name == e.name))
    {
        return Err(format!("시나리오가 없는 기대: {}", expect.name));
    }
    Ok(scenarios
        .iter()
        .filter_map(|scenario| {
            let expect = expectations.iter().find(|e| e.name == scenario.name)?;
            let actual = run(scenario, knowledge);
            let checks = judge(expect, &actual);
            Some(Row {
                expect: expect.clone(),
                actual,
                checks,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use analyzer::{Evidence, Service};

    use super::*;
    use crate::scenario_expect::{BlameKind, Kind};
    use crate::scenario_render::render;
    use crate::score::Expect;

    fn scenario(name: &str) -> Scenario {
        Scenario {
            name: name.to_owned(),
            alert: "backend error logs".to_owned(),
            alert_at: 1_000,
            service: Service::new("backend"),
            now: 1_100,
            evidence: Evidence::default(),
            expect: Expect::Unknown,
            suspect: None,
            known_gap: None,
        }
    }

    fn expectation(name: &str, kind: Kind, document: &str) -> Expectation {
        Expectation {
            name: name.to_owned(),
            kind,
            document: document.to_owned(),
            model_called: None,
            blame: Some(vec![BlameKind::NotDeploy]),
            suspects_include: Vec::new(),
            nature: None,
            known_gap: None,
            note: None,
        }
    }

    #[test]
    fn every_scenario_needs_an_expectation_and_every_expectation_a_scenario() {
        let knowledge = Knowledge::default();
        let known = [expectation("a", Kind::Repro, "none")];

        let missing = evaluate(&[scenario("a"), scenario("b")], &known, &knowledge)
            .err()
            .unwrap();
        let orphan = evaluate(&[], &known, &knowledge).err().unwrap();

        assert!(missing.contains("기대가 없는 시나리오: b"), "{missing}");
        assert!(orphan.contains("시나리오가 없는 기대: a"), "{orphan}");
    }

    #[test]
    fn a_known_gap_is_reported_separately_and_a_closed_gap_or_a_failure_is_a_problem() {
        let knowledge = Knowledge::default();
        let mut gap = expectation("gap", Kind::Synthetic, "x.md");
        gap.known_gap = Some("문구가 달라 못 찾음".to_owned());
        let mut noted = expectation("noted", Kind::Synthetic, "none");
        noted.note = Some("처음 기대가 틀려서 고쳤다".to_owned());
        let mut closed = expectation("closed", Kind::Synthetic, "none");
        closed.known_gap = Some("이미 해소됨".to_owned());
        let rows = evaluate(
            &[
                scenario("gap"),
                scenario("closed"),
                scenario("bad"),
                scenario("ok"),
            ],
            &[
                gap,
                closed,
                expectation("bad", Kind::Synthetic, "x.md"),
                expectation("ok", Kind::Synthetic, "none"),
            ],
            &knowledge,
        )
        .unwrap();

        let report = render(&rows);
        let problems = problems(&rows);

        assert!(
            report.contains(
                "| gap | 합성 | x.md → none | 알려진 한계 | 문서: 기대 x.md, 실제 none |  |"
            ),
            "{report}"
        );
        assert!(
            report.contains("| closed | 합성 | none → none | 한계 해소 |  |  |"),
            "{report}"
        );
        assert_eq!(
            problems,
            [
                "closed: 알려진 한계가 해소됐다. 기대 파일에서 known_gap을 지운다",
                "bad: 기대와 다르다"
            ]
        );
    }

    #[test]
    fn a_declared_gap_only_excuses_the_document_check() {
        let mut gap = expectation("gap", Kind::Synthetic, "x.md");
        gap.known_gap = Some("문구가 달라 못 찾음".to_owned());
        gap.blame = Some(vec![BlameKind::Certain]);

        let rows = evaluate(&[scenario("gap")], &[gap], &Knowledge::default()).unwrap();

        assert_eq!(problems(&rows), ["gap: 기대와 다르다"]);
    }

    #[test]
    fn duplicate_scenario_names_are_rejected_even_across_sources() {
        let known = [expectation("a", Kind::Repro, "none")];

        let error = evaluate(
            &[scenario("a"), scenario("a")],
            &known,
            &Knowledge::default(),
        )
        .err()
        .unwrap();

        assert!(error.contains("a: 시나리오 이름이 중복됨"), "{error}");
    }

    #[test]
    fn the_report_summarizes_by_kind_and_lists_every_scenario_with_its_mismatches() {
        let knowledge = Knowledge::default();
        let rows = evaluate(
            &[scenario("ok"), scenario("bad"), scenario("synthetic")],
            &[
                expectation("ok", Kind::Repro, "none"),
                expectation("bad", Kind::Repro, "x.md"),
                expectation("synthetic", Kind::Synthetic, "none"),
            ],
            &knowledge,
        )
        .unwrap();

        let report = render(&rows);

        for expected in [
            "| 재현 | 2 | 1 | 0 | 0 | 1 | 1 | 0 |",
            "| 합성 | 1 | 1 | 0 | 0 | 0 | 1 | 0 |",
            "| ok | 재현 | none → none | 통과 |  |  |",
            "| bad | 재현 | x.md → none | 실패 | 문서: 기대 x.md, 실제 none |  |",
        ] {
            assert!(report.contains(expected), "{expected}\n{report}");
        }
    }
}
