use analyzer::{Analysis, ErrorGroup, KnowledgeOrigin, KnownMatch, SkipReason, Suspect};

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
    rendered(report, None)
}

fn rendered(report: analyzer::Report, grafana_url: Option<&str>) -> String {
    render(
        &Notice::Incident {
            incident: 7,
            report,
        },
        grafana_url,
    )
    .text
}

#[test]
fn k1_알려진_장애는_문서_이름과_근거_출처와_조치_인용을_보여_준다() {
    let operation = shown(KnowledgeOrigin::Operation, "다시 연결한다.", None);
    let repro = shown(KnowledgeOrigin::Repro, "다시 연결한다.", None);

    assert!(
        operation.contains("알려진 장애: a-doc.md (문서 근거: 운영)"),
        "{operation}"
    );
    assert!(
        operation.contains("a-doc.md의 조치(인용): 다시 연결한다."),
        "{operation}"
    );
    assert!(
        repro.contains("알려진 장애: a-doc.md (문서 근거: 재현만, 운영 검증 전)"),
        "{repro}"
    );
}

#[test]
fn k2_조치는_한_줄로_이스케이프해서_멘션과_링크와_코드블록이_동작하지_않는다() {
    let hostile = shown(
        KnowledgeOrigin::Operation,
        "@everyone <@123> [x](http://e.example) ```code``` **굵게**\n둘째 줄",
        None,
    );

    assert!(
        hostile.contains(
            "a-doc.md의 조치(인용): \\@everyone \\<\\@123\\> \\[x\\]\\(http://e.example\\) \\`\\`\\`code\\`\\`\\` \\*\\*굵게\\*\\* 둘째 줄"
        ),
        "{hostile}"
    );
}

#[test]
fn k3_모델을_건너뛴_사건에도_조치_인용이_나온다() {
    let text = shown(
        KnowledgeOrigin::Operation,
        "다시 연결한다.",
        Some(Analysis::Skipped(SkipReason::KnownIncident)),
    );

    assert!(text.contains("모델 분석 건너뜀"), "{text}");
    assert!(
        text.contains("a-doc.md의 조치(인용): 다시 연결한다."),
        "{text}"
    );
}

#[test]
fn k4_모델_추정과_로그_링크와_의심이_모두_있어도_조치_인용은_끝까지_나오고_길이는_상한_안이다() {
    let mut report = report(&[alert("backend", T0)], true);
    report.known_incident = Some(KnownMatch {
        source: "a-doc.md".to_owned(),
        visitor_triggerable: false,
        origin: KnowledgeOrigin::Repro,
        action: "다".repeat(400),
    });
    report.suspects = (0..3)
        .map(|index| Suspect::NewError {
            first: ErrorGroup {
                fingerprint: format!("f{index}"),
                logger: format!("c.t.Service{index}"),
                first_seen_unix: T0,
                count: 3,
                trace_ids: vec!["0123456789abcdef".to_owned()],
            },
            most_frequent: None,
        })
        .collect();

    let text = rendered(report, Some("https://grafana.example"));

    assert!(text.contains(&"다".repeat(400)), "{text}");
    assert!(text.chars().count() <= 1901, "{}", text.chars().count());
    assert!(text.contains("c.t.Service2"), "{text}");
}
