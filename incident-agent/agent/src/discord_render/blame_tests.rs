use analyzer::{Blame, Condition};

use super::*;
use crate::test_support::{T0, alert, report};

fn shown(blame: Blame, summary: Option<&str>) -> String {
    let mut report = report(&[alert("backend", T0)], true);
    report.blame = blame;
    report.deploy_summary = summary.map(str::to_owned);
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
fn d10_확실하면_배포_탓이_확실하다고_보여_준다() {
    assert!(shown(Blame::Certain, None).contains("배포 탓: 확실"));
}

#[test]
fn d11_애매하면_못_넘은_조건과_모델_요약을_보여_준다() {
    let text = shown(
        Blame::Ambiguous {
            unmet: vec![Condition::ChangedSource, Condition::Burst],
        },
        Some("배포 직후 시작했지만 바뀐 파일이 아니다"),
    );

    assert!(text.contains("배포 탓: 애매"), "{text}");
    assert!(text.contains("바뀐 파일에서 난 오류, 폭발형"), "{text}");
    assert!(
        text.contains("배포 직후 시작했지만 바뀐 파일이 아니다"),
        "{text}"
    );
}

#[test]
fn p1_관찰_중이면_관찰이_끝난_뒤_판정한다고_보여_준다() {
    let text = shown(
        Blame::Pending {
            unmet: Vec::new(),
            deploy_sha: String::new(),
        },
        None,
    );

    assert!(text.contains("배포 탓: 관찰이 끝나면 판정"), "{text}");
}

#[test]
fn d3_배포_탓이_아니면_따로_보여_주지_않는다() {
    assert!(!shown(Blame::NotDeploy, None).contains("배포 탓"));
}

#[test]
fn f10_기능_저하_사건은_복구_조치_없이_안내만_한다고_보여_준다() {
    let mut report = report(&[alert("backend", T0)], true);
    report.degraded = true;

    let text = render(
        &Notice::Incident {
            incident: 7,
            report,
        },
        None,
    )
    .text;

    assert!(text.contains("기능 저하"), "{text}");
    assert!(text.contains("복구 조치 없이"), "{text}");
}
