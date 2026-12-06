use std::fmt::Write;

use crate::eval_cases::{EvalCase, REPRO, SYNTHETIC_KIND, VARIANT};
use crate::retrieval::Observation;
use crate::retrieval_score::{Tally, Verdict, judge};

const THRESHOLDS: [f32; 6] = [0.30, 0.40, 0.50, 0.60, 0.70, 0.80];

pub(crate) fn render(embed_model: &str, cases: &[EvalCase], observed: &[Observation]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# 문서 검색 평가 (임베딩 모델: {embed_model})\n");
    let _ = writeln!(
        out,
        "- 색인에는 `knowledge-drafts/`의 초안이 확정된 것으로 들어 있다(운영 분석기에는 없는 문서).\n- 재현 사례와 그 변형은 문서를 쓸 때 본 데이터라 점수가 부풀 수 있다. 독립적인 평가는 합성 사례뿐이다.\n"
    );
    for kind in [REPRO, SYNTHETIC_KIND, VARIANT] {
        let selected: Vec<usize> = (0..cases.len())
            .filter(|&index| cases[index].kind == kind)
            .collect();
        let _ = writeln!(out, "## 요약: {kind} 사례 {}개\n", selected.len());
        let _ = writeln!(
            out,
            "| 방법 | 정답 있음 | 맞춤 | 다른 문서 | 못 찾음 | 정답 없음 | 모름 맞춤 | 지어낸 안내 | 틀린 안내율 |"
        );
        let _ = writeln!(out, "|---|---|---|---|---|---|---|---|---|");
        let exact = |index: usize| observed[index].exact.clone();
        let _ = writeln!(
            out,
            "{}",
            summary_row("정확 일치", &selected, cases, &exact)
        );
        for threshold in THRESHOLDS {
            let answer = |index: usize| above(&observed[index], threshold);
            let label = format!("임베딩 ≥{threshold:.2}");
            let _ = writeln!(out, "{}", summary_row(&label, &selected, cases, &answer));
        }
        let _ = writeln!(out);
    }
    let _ = writeln!(out, "## 사례별\n");
    let _ = writeln!(
        out,
        "| 사례 | 종류 | 정답 | 정확 일치 | 임베딩 1위 (유사도) |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|");
    for (case, seen) in cases.iter().zip(observed) {
        let nearest = seen
            .nearest
            .as_ref()
            .map_or("-".to_owned(), |n| format!("{} ({:.3})", n.source, n.score));
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {nearest} |",
            case.name,
            case.kind,
            case.expected.unwrap_or("없음"),
            seen.exact.as_deref().unwrap_or("-"),
        );
    }
    out
}

fn above(observation: &Observation, threshold: f32) -> Option<String> {
    observation
        .nearest
        .as_ref()
        .filter(|nearest| nearest.at_least(threshold))
        .map(|nearest| nearest.source.clone())
}

fn summary_row(
    label: &str,
    selected: &[usize],
    cases: &[EvalCase],
    answer: &dyn Fn(usize) -> Option<String>,
) -> String {
    let verdicts: Vec<Verdict> = selected
        .iter()
        .map(|&index| judge(cases[index].expected, answer(index).as_deref()))
        .collect();
    let tally = Tally::of(&verdicts);
    format!(
        "| {label} | {} | {} | {} | {} | {} | {} | {} | {:.1}% |",
        tally.positives(),
        tally.hit,
        tally.wrong_doc,
        tally.missed,
        tally.negatives(),
        tally.rejected,
        tally.spurious,
        tally.wrong_rate() * 100.0
    )
}

#[cfg(test)]
mod tests {
    use analyzer::{Evidence, Nearest};

    use super::*;

    fn case(name: &str, kind: &'static str, expected: Option<&'static str>) -> EvalCase {
        EvalCase {
            name: name.to_owned(),
            kind,
            alerts: Vec::new(),
            now: 0,
            evidence: Evidence::default(),
            expected,
        }
    }

    fn seen(exact: Option<&str>, source: &str, score: f32) -> Observation {
        Observation {
            exact: exact.map(str::to_owned),
            nearest: Some(Nearest {
                source: source.to_owned(),
                score,
            }),
        }
    }

    #[test]
    fn embedding_rows_apply_the_threshold_inclusively_and_count_each_verdict_in_its_column() {
        let cases = [
            case("with-doc", REPRO, Some("a.md")),
            case("without-doc", REPRO, None),
        ];
        let observed = [seen(Some("a.md"), "a.md", 0.65), seen(None, "a.md", 0.50)];

        let report = render("fake", &cases, &observed);

        for row in [
            "| 정확 일치 | 1 | 1 | 0 | 0 | 1 | 1 | 0 | 0.0% |",
            "| 임베딩 ≥0.30 | 1 | 1 | 0 | 0 | 1 | 0 | 1 | 50.0% |",
            "| 임베딩 ≥0.50 | 1 | 1 | 0 | 0 | 1 | 0 | 1 | 50.0% |",
            "| 임베딩 ≥0.60 | 1 | 1 | 0 | 0 | 1 | 1 | 0 | 0.0% |",
            "| 임베딩 ≥0.70 | 1 | 0 | 0 | 1 | 1 | 1 | 0 | 0.0% |",
            "| with-doc | 재현 | a.md | a.md | a.md (0.650) |",
        ] {
            assert!(report.contains(row), "{row}\n{report}");
        }
    }
}
