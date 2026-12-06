use std::fmt::Write;

use analyzer::Knowledge;

use crate::scenario_expect::{Expectation, Kind};
use crate::scenario_judge::{Check, citations, judge};
use crate::scenario_run::{Actual, run};
use crate::scenarios::Scenario;

const QUOTE_CHARS: usize = 60;

pub(crate) struct Row {
    pub(crate) expect: Expectation,
    pub(crate) actual: Actual,
    pub(crate) checks: Vec<Check>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Passed,
    Failed,
    KnownGap,
    GapClosed,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Passed => "통과",
            Self::Failed => "실패",
            Self::KnownGap => "알려진 한계",
            Self::GapClosed => "한계 해소",
        }
    }
}

impl Row {
    fn status(&self) -> Status {
        let matched = self.checks.iter().all(|check| check.ok);
        match (matched, self.expect.known_gap.is_some()) {
            (true, false) => Status::Passed,
            (false, false) => Status::Failed,
            (false, true) => Status::KnownGap,
            (true, true) => Status::GapClosed,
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

pub(crate) fn evaluate(
    scenarios: &[Scenario],
    expectations: &[Expectation],
    knowledge: &Knowledge,
) -> Result<Vec<Row>, String> {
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

fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Repro => "재현",
        Kind::Synthetic => "합성",
        Kind::Operation => "운영",
    }
}

pub(crate) fn render(rows: &[Row]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# 분석기 시나리오 결과\n");
    let _ = writeln!(
        out,
        "| 출처 | 시나리오 | 전부 일치 | 정답 인용 | 틀린 인용 | 놓침 | 정답 없음 맞춤 | 알려진 한계 |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|---|");
    for kind in [Kind::Repro, Kind::Synthetic, Kind::Operation] {
        let selected: Vec<&Row> = rows.iter().filter(|r| r.expect.kind == kind).collect();
        if selected.is_empty() {
            continue;
        }
        let pairs: Vec<_> = selected.iter().map(|r| (&r.expect, &r.actual)).collect();
        let counted = citations(&pairs);
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} | {} |",
            kind_label(kind),
            selected.len(),
            selected
                .iter()
                .filter(|r| r.status() == Status::Passed)
                .count(),
            counted.right,
            counted.wrong,
            counted.missed,
            counted.correctly_none,
            selected
                .iter()
                .filter(|r| r.status() == Status::KnownGap)
                .count()
        );
    }
    let _ = writeln!(out, "\n## 시나리오별\n");
    let _ = writeln!(
        out,
        "| 시나리오 | 출처 | 문서 | 결과 | 어긋난 항목 | 안내에 실릴 조치 인용 |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|");
    for row in rows {
        let _ = writeln!(out, "{}", row_line(row));
    }
    let notes: Vec<String> = rows
        .iter()
        .filter_map(|row| {
            Some(format!(
                "- {}: {}",
                row.expect.name,
                row.expect.note.as_ref()?
            ))
        })
        .collect();
    if !notes.is_empty() {
        let _ = writeln!(
            out,
            "\n## 기대 메모 (수정 기록 포함)\n\n{}",
            notes.join("\n")
        );
    }
    out
}

fn row_line(row: &Row) -> String {
    let mismatches: Vec<String> = row
        .checks
        .iter()
        .filter(|check| !check.ok)
        .map(|check| {
            format!(
                "{}: 기대 {}, 실제 {}",
                check.item, check.expected, check.actual
            )
        })
        .collect();
    let quote = row.actual.action.as_deref().map_or(String::new(), |text| {
        let flat: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        flat.chars().take(QUOTE_CHARS).collect()
    });
    format!(
        "| {} | {} | {} → {} | {} | {} | {} |",
        row.expect.name,
        kind_label(row.expect.kind),
        row.expect.document,
        row.actual.document,
        row.status().label(),
        mismatches.join("; "),
        quote
    )
}

#[cfg(test)]
mod tests {
    use analyzer::{Evidence, Service};

    use super::*;
    use crate::scenario_expect::BlameKind;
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
