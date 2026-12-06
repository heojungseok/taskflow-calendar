use analyzer::{Analysis, KnowledgeOrigin, KnownMatch, SkipReason};

use super::*;
use crate::test_support::{T0, alert, report};

fn shown(origin: KnowledgeOrigin, action: &str, analysis: Option<Analysis>) -> String {
    let mut report = report(&[alert("backend", T0)], true);
    report.known_incident = Some(KnownMatch {
        source: "a-doc.md".to_owned(),
        visitor_triggerable: false,
        origin,
        action: action.to_owned(),
    });
    if let Some(analysis) = analysis {
        report.analysis = analysis;
    }
    render(
        &Notice::Incident {
            incident: 7,
            report,
        },
        None,
    )
    .text
}

#[test]
fn k1_알려진_장애는_문서_이름과_근거_출처와_조치_인용을_보여_준다() {
    let operation = shown(KnowledgeOrigin::Operation, "다시 연결한다.", None);
    let repro = shown(KnowledgeOrigin::Repro, "다시 연결한다.", None);

    assert!(
        operation.contains("알려진 장애: a-doc.md (운영 확인)"),
        "{operation}"
    );
    assert!(
        operation.contains("문서의 조치(인용): 다시 연결한다."),
        "{operation}"
    );
    assert!(
        repro.contains("알려진 장애: a-doc.md (재현만 확인, 운영에서는 검증 전)"),
        "{repro}"
    );
}

#[test]
fn k2_조치는_한_줄로_이스케이프하고_길면_잘라도_코드가_고른_의심은_남는다() {
    let hostile = shown(
        KnowledgeOrigin::Operation,
        "@everyone **굵게**\n둘째 줄",
        None,
    );
    assert!(
        hostile.contains("문서의 조치(인용): \\@everyone \\*\\*굵게\\*\\* 둘째 줄"),
        "{hostile}"
    );

    let long = shown(KnowledgeOrigin::Operation, &"가".repeat(500), None);
    assert!(long.contains(&format!("{}…", "가".repeat(400))), "{long}");
    assert!(!long.contains(&"가".repeat(401)), "{long}");
    assert!(long.contains("코드가 고른 의심"), "{long}");
}

#[test]
fn k3_모델을_건너뛴_사건에도_조치_인용이_나온다() {
    let text = shown(
        KnowledgeOrigin::Operation,
        "다시 연결한다.",
        Some(Analysis::Skipped(SkipReason::KnownIncident)),
    );

    assert!(text.contains("모델 분석 건너뜀"), "{text}");
    assert!(text.contains("문서의 조치(인용): 다시 연결한다."), "{text}");
}
