use super::*;

pub(crate) const A: &str = "1f2a9320000000000000000000000000000000ab";
pub(crate) const B: &str = "e48a8e1a0ec361934fd097afaa9ddd0e48cb0c69";
const C: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const F: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

pub(crate) type R = (&'static str, &'static str, &'static str);

pub(crate) fn journal(rows: &[R]) -> Journal {
    let body: Vec<String> = rows
        .iter()
        .map(|(sha, status, scope)| {
            format!("2025-11-26T00:00:00Z\t{sha}\t{status}\t{scope}\t42\thash")
        })
        .collect();
    parse(&body.join("\n")).unwrap()
}

fn target(rows: &[R]) -> Option<String> {
    journal(rows)
        .rollback()
        .map(|r| r.target.as_str().to_owned())
}

pub(crate) const RELEASE: [R; 3] = [
    (B, "deployment-running", "backend"),
    (B, "observing", "backend"),
    (B, "success", "backend"),
];

pub(crate) fn with_before(before: &[R], release: &[R]) -> Vec<R> {
    [before, release].concat()
}

#[test]
fn 직전_backend_성공이_있으면_그_sha가_되돌릴_대상이다() {
    let rows = with_before(&[(A, "success", "full")], &RELEASE);
    assert_eq!(target(&rows).as_deref(), Some(A));
}

#[test]
fn 되돌리기는_관찰한_sha와_대상을_함께_돌려준다() {
    let rows = with_before(&[(A, "success", "backend")], &RELEASE);
    let rows = [&rows[..], &[(F, "success", "frontend")]].concat();
    let rollback = journal(&rows).rollback().unwrap();
    assert_eq!(rollback.observed.as_str(), B);
    assert_eq!(rollback.target.as_str(), A);
}

#[test]
fn 끝난_frontend_행_뒤에도_되돌릴_수_있다() {
    for status in ["success", "reconciled"] {
        let rows = with_before(&[(A, "success", "backend")], &RELEASE);
        let rows = [&rows[..], &[(F, status, "frontend")]].concat();
        assert_eq!(target(&rows).as_deref(), Some(A), "{status}");
    }
}

#[test]
fn 미해결_frontend_행이_마지막이면_거부한다() {
    for status in [
        "deployment-failed",
        "deployment-running",
        "rolled-back",
        "observing",
    ] {
        let rows = with_before(&[(A, "success", "backend")], &RELEASE);
        let rows = [&rows[..], &[(F, status, "frontend")]].concat();
        assert_eq!(target(&rows), None, "{status}");
    }
}

#[test]
fn 사이의_frontend_배포는_건너뛴다() {
    let rows = with_before(
        &[(A, "success", "backend"), (F, "success", "frontend")],
        &RELEASE,
    );
    assert_eq!(target(&rows).as_deref(), Some(A));
}

#[test]
fn full_체인은_승인_행을_건너뛰고_직전_배포를_찾는다() {
    let rows = [
        (A, "success", "full"),
        (B, "pending-approval", "full"),
        (B, "approval-running", "full"),
        (B, "deployment-running", "full"),
        (B, "observing", "full"),
        (B, "success", "full"),
    ];
    assert_eq!(target(&rows).as_deref(), Some(A));
}

#[test]
fn full_배포_앞이_backend_성공이어도_된다() {
    let rows = [
        (A, "success", "backend"),
        (B, "retry-runtime", "full"),
        (B, "observing", "full"),
        (B, "success", "full"),
    ];
    assert_eq!(target(&rows).as_deref(), Some(A));
}

#[test]
fn 정보성_agent_observability_행은_어디에_있어도_무시한다() {
    let rows = [
        (A, "success", "backend"),
        (C, "success", "observability"),
        (B, "deployment-running", "backend"),
        (C, "deployment-running", "agent"),
        (B, "observing", "backend"),
        (C, "success", "observability"),
        (B, "success", "backend"),
        (B, "no-change", "none"),
        (C, "ci-rejected", "none"),
        (C, "classification-required", "none"),
        (C, "reconciled-classification-required", "none"),
        (C, "success", "agent"),
        (C, "success", "observability"),
    ];
    assert_eq!(target(&rows).as_deref(), Some(A));
}

#[test]
fn 앞이_성공이_아니거나_범위가_다르면_거부한다() {
    for before in [
        (A, "rolled-back", "backend"),
        (A, "approval-failed", "backend"),
        (A, "success", "none"),
        (A, "success", "frontend-x"),
    ] {
        assert_eq!(
            target(&with_before(&[before], &RELEASE)),
            None,
            "{before:?}"
        );
    }
}

#[test]
fn 앞선_배포가_없거나_같은_sha뿐이면_거부한다() {
    assert_eq!(target(&RELEASE), None);
    let same = with_before(&[(B, "success", "backend")], &RELEASE);
    assert_eq!(target(&same), None);
}

#[test]
fn 마지막이_관찰_성공_쌍이_아니면_거부한다() {
    let before = [(A, "success", "full")];
    let unsettled = [
        vec![
            (B, "observing", "backend"),
            (B, "deployment-failed", "backend"),
        ],
        vec![(B, "observing", "backend"), (C, "success", "backend")],
        vec![(B, "observing", "backend"), (B, "rolled-back", "backend")],
        vec![(B, "observing", "full"), (B, "success", "backend")],
        vec![
            (B, "success", "backend"),
            (B, "deployment-running", "backend"),
        ],
        vec![(B, "observing", "frontend"), (B, "success", "frontend")],
    ];
    for tail in unsettled {
        assert_eq!(target(&with_before(&before, &tail)), None, "{tail:?}");
    }
}

#[test]
fn 행이_없으면_되돌릴_수_없다() {
    assert_eq!(target(&[]), None);
}

#[test]
fn 재시작은_마지막_운영_행이_success_또는_rolled_back일_때만_허용한다() {
    let allowed = |rows: &[R]| journal(rows).restart_allowed();
    assert!(allowed(&[(A, "success", "frontend")]));
    assert!(allowed(&[
        (A, "success", "backend"),
        (B, "rolled-back", "backend")
    ]));
    assert!(!allowed(&[
        (A, "success", "backend"),
        (B, "deployment-running", "backend")
    ]));
    assert!(!allowed(&[]));
}

#[test]
fn 되돌린_직후_받아들인_reconciled는_재시작을_허용하고_다른_reconciled는_막는다() {
    let allowed = |rows: &[R]| journal(rows).restart_allowed();
    assert!(allowed(&[
        (A, "success", "backend"),
        (B, "rolled-back", "backend"),
        (B, "reconciled", "backend"),
        (C, "no-change", "none"),
    ]));
    assert!(!allowed(&[
        (A, "success", "backend"),
        (B, "rollback-failed", "backend"),
        (B, "reconciled", "backend"),
    ]));
    assert!(!allowed(&[
        (A, "rolled-back", "backend"),
        (B, "reconciled", "backend"),
    ]));
    assert!(!allowed(&[
        (A, "success", "backend"),
        (B, "deployment-failed", "backend"),
        (B, "reconciled", "backend"),
    ]));
    assert!(!allowed(&[(B, "reconciled", "backend")]));
    assert!(allowed(&[
        (B, "rolled-back", "backend"),
        (C, "no-change", "none"),
        (B, "reconciled", "backend"),
    ]));
}

#[test]
fn 재시작_판단은_observability_agent_정보성_행을_제외한다() {
    let rows = [
        (A, "success", "backend"),
        (B, "deployment-failed", "observability"),
        (C, "deployment-running", "agent"),
        (C, "no-change", "none"),
    ];
    assert!(journal(&rows).restart_allowed());
    let unsettled = [
        (A, "deployment-running", "backend"),
        (B, "success", "observability"),
    ];
    assert!(!journal(&unsettled).restart_allowed());
}

#[test]
fn 마지막_운영_success_행을_돌려준다() {
    let body = format!(
        "2025-11-26T01:00:00Z\t{A}\tsuccess\tfull\t1\th\n2025-11-26T02:00:00Z\t{B}\tdeployment-running\tbackend\t1\th\n2025-11-26T03:00:00Z\t{C}\tsuccess\tobservability\t1\th\n"
    );
    let last = parse(&body).unwrap().last_success().unwrap();
    assert_eq!(last.time, "2025-11-26T01:00:00Z");
    assert_eq!(last.sha.as_str(), A);
    assert_eq!(last.scope, "full");
    assert!(
        journal(&[(A, "deployment-running", "full")])
            .last_success()
            .is_none()
    );
}

#[test]
fn 형식이_틀리면_전체가_실패한다() {
    let ok = format!("t\t{A}\tsuccess\tfull\t1\th");
    assert!(parse(&format!("{ok}\n\n{ok}\n")).is_ok());
    for bad in [
        "garbage line".to_owned(),
        "t\txyz\tsuccess\tfull\t1\th".to_owned(),
        format!("{ok}\textra"),
        format!("t\t{A}\tsuccess\tfull\t1"),
    ] {
        let body = format!("{ok}\n{bad}\n");
        assert_eq!(parse(&body).err(), Some(ReadError::Malformed), "{bad}");
    }
    assert_eq!(
        read(Path::new("/nonexistent/journal.tsv")).err(),
        Some(ReadError::Unreadable)
    );
}

#[test]
fn 같은_sha가_실패한_뒤_재시도로_관찰을_통과해도_직전_배포로_되돌린다() {
    let retried = with_before(
        &[
            (A, "success", "backend"),
            (B, "deployment-failed", "backend"),
            (B, "deployment-running", "backend"),
        ],
        &RELEASE,
    );
    assert_eq!(target(&retried).as_deref(), Some(A));
    let reapproved = [
        (A, "success", "full"),
        (B, "approval-failed", "full"),
        (B, "pending-approval", "full"),
        (B, "approval-running", "full"),
        (B, "observing", "full"),
        (B, "success", "full"),
    ];
    assert_eq!(target(&reapproved).as_deref(), Some(A));
}

#[test]
fn 두_backend_배포_사이의_no_change_행은_대상을_지우지_않는다() {
    let rows = with_before(
        &[(A, "success", "backend"), (C, "no-change", "none")],
        &RELEASE,
    );
    assert_eq!(target(&rows).as_deref(), Some(A));
}

#[test]
fn 두_backend_배포_사이의_reconciled_행은_대상을_지우지_않는다() {
    let rows = with_before(
        &[(A, "success", "backend"), (C, "reconciled", "backend")],
        &RELEASE,
    );
    assert_eq!(target(&rows).as_deref(), Some(A));
}

#[test]
fn 되돌려진_배포_뒤의_새_배포는_되돌려져_돌던_이전_이미지를_대상으로_한다() {
    let rows = with_before(
        &[
            (A, "success", "backend"),
            (C, "deployment-running", "backend"),
            (C, "observing", "backend"),
            (C, "rolled-back", "backend"),
            (C, "reconciled", "backend"),
        ],
        &RELEASE,
    );
    assert_eq!(target(&rows).as_deref(), Some(A));
}
