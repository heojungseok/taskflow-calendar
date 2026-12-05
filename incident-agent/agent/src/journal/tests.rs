use std::fs;

use incident::DeployScope;

use super::*;

const A: &str = "1f2a9320000000000000000000000000000000ab";
const B: &str = "e48a8e1a0ec361934fd097afaa9ddd0e48cb0c69";
const C: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const F: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn deploy_from(rows: &[String]) -> Option<Deploy> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.tsv");
    fs::write(&path, rows.join("\n") + "\n").unwrap();
    last_deploy(&path)
}

fn row(time: &str, sha: &str, state: &str, scope: &str) -> String {
    format!("{time}\t{sha}\t{state}\t{scope}\t42\thash")
}

fn backend_release(sha: &str, hour: u32) -> Vec<String> {
    let at = format!("2025-11-26T{hour:02}:00:00Z");
    vec![
        row(&at, sha, "deployment-running", "backend"),
        row(&at, sha, "observing", "backend"),
        row(&at, sha, "success", "backend"),
    ]
}

fn after(mut rows: Vec<String>, more: Vec<String>) -> Vec<String> {
    rows.extend(more);
    rows
}

#[test]
fn t35_실행기가_받아들이는_backend_배포는_되돌릴_sha를_담는다() {
    let rows = after(
        vec![row("2025-11-26T00:00:00Z", A, "success", "full")],
        backend_release(B, 1),
    );
    let deploy = deploy_from(&rows).unwrap();
    assert_eq!(deploy.sha.as_str(), B);
    assert_eq!(deploy.previous_sha.as_str(), A);
    assert_eq!(deploy.scope, DeployScope::Backend);
    assert_eq!(deploy.at_unix, 1_764_118_800);
}

#[test]
fn t35_사이의_frontend_배포는_건너뛰고_정보_행은_무시한다() {
    let mut rows = vec![
        row("2025-11-26T00:00:00Z", A, "success", "backend"),
        row("2025-11-26T00:30:00Z", F, "success", "frontend"),
    ];
    rows.extend(backend_release(B, 1));
    rows.push(row("2025-11-26T02:00:00Z", B, "no-change", "none"));
    let deploy = deploy_from(&rows).unwrap();
    assert_eq!(deploy.previous_sha.as_str(), A);
    assert_eq!(deploy.scope, DeployScope::Backend);
}

#[test]
fn t35_분석기_배포_행은_사이에_있든_뒤에_있든_건너뛴다() {
    let agent_at =
        |hour: u32, state: &str| row(&format!("2025-11-26T{hour:02}:30:00Z"), C, state, "agent");
    let mut rows = vec![
        row("2025-11-26T00:00:00Z", A, "success", "backend"),
        agent_at(0, "deployment-running"),
        agent_at(0, "success"),
    ];
    rows.extend(backend_release(B, 1));
    rows.push(agent_at(1, "deployment-running"));
    rows.push(agent_at(1, "deployment-failed"));
    rows.push(agent_at(2, "success"));
    let deploy = deploy_from(&rows).unwrap();
    assert_eq!(deploy.sha.as_str(), B);
    assert_eq!(deploy.previous_sha.as_str(), A);
    assert_eq!(deploy.scope, DeployScope::Backend);
}

#[test]
fn t35_backend_관찰과_성공_사이에_낀_분석기_배포_행도_건너뛴다() {
    let mut release = backend_release(B, 1);
    release.insert(2, row("2025-11-26T01:10:00Z", C, "success", "agent"));
    let rows = after(
        vec![row("2025-11-26T00:00:00Z", A, "success", "backend")],
        release,
    );
    let deploy = deploy_from(&rows).unwrap();
    assert_eq!(deploy.previous_sha.as_str(), A);
    assert_eq!(deploy.scope, DeployScope::Backend);
}

#[test]
fn t35_앞이_migration이거나_성공이_아니면_되돌릴_수_없는_범위로_낸다() {
    for before in [
        row("2025-11-26T00:00:00Z", A, "success", "migration"),
        row("2025-11-26T00:00:00Z", A, "approval-failed", "backend"),
        row("2025-11-26T00:00:00Z", A, "success", "none"),
    ] {
        let deploy = deploy_from(&after(vec![before], backend_release(B, 1))).unwrap();
        assert_ne!(deploy.scope, DeployScope::Backend);
    }
}

#[test]
fn t35_앞선_배포가_없거나_같은_sha뿐이면_되돌릴_수_없는_범위로_낸다() {
    let deploy = deploy_from(&backend_release(B, 1)).unwrap();
    assert_ne!(deploy.scope, DeployScope::Backend);
    let same = after(
        vec![row("2025-11-26T00:00:00Z", B, "success", "backend")],
        backend_release(B, 1),
    );
    assert_ne!(deploy_from(&same).unwrap().scope, DeployScope::Backend);
}

#[test]
fn t35_마지막_행이_성공이_아니면_되돌릴_수_없는_범위로_낸다() {
    let mut rows = after(
        vec![row("2025-11-26T00:00:00Z", A, "success", "full")],
        backend_release(B, 1),
    );
    rows.push(row(
        "2025-11-26T02:00:00Z",
        C,
        "deployment-running",
        "backend",
    ));
    assert_ne!(deploy_from(&rows).unwrap().scope, DeployScope::Backend);
}

#[test]
fn t35_범위_매핑과_none_unknown_행_무시() {
    for (name, scope) in [
        ("frontend", DeployScope::Frontend),
        ("full", DeployScope::Full),
    ] {
        let deploy = deploy_from(&[
            row("2025-11-26T00:00:00Z", A, "success", "full"),
            row("2025-11-26T01:00:00Z", B, "success", name),
        ])
        .unwrap();
        assert_eq!(deploy.scope, scope);
        assert_eq!(deploy.sha.as_str(), B);
    }
    let deploy = deploy_from(&[
        row("2025-11-26T00:00:00Z", A, "success", "full"),
        row("2025-11-26T02:00:00Z", C, "success", "none"),
        row("2025-11-26T03:00:00Z", C, "success", "unknown"),
    ])
    .unwrap();
    assert_eq!(deploy.sha.as_str(), A);
}

#[test]
fn t35_행이_없거나_형식이_틀리면_none이다() {
    assert!(deploy_from(&[]).is_none());
    assert!(deploy_from(&["garbage line".to_owned()]).is_none());
    let bad_sha = deploy_from(&[
        row("2025-11-26T00:00:00Z", A, "success", "full"),
        row("2025-11-26T01:00:00Z", "xyz", "success", "full"),
    ]);
    assert!(bad_sha.is_none());
    let extra_column = format!(
        "{}\textra",
        row("2025-11-26T00:00:00Z", A, "success", "full")
    );
    assert!(deploy_from(&[extra_column]).is_none());
    assert!(last_deploy(Path::new("/nonexistent/journal.tsv")).is_none());
}

#[test]
fn t35_뒤에_frontend_배포가_있어도_관찰을_통과한_backend_배포를_되돌릴_수_있게_낸다() {
    let rows = after(
        after(
            vec![row("2025-11-26T09:00:00Z", A, "success", "backend")],
            backend_release(B, 10),
        ),
        vec![row("2025-11-26T11:00:00Z", F, "success", "frontend")],
    );
    let deploy = deploy_from(&rows).unwrap();
    assert_eq!(deploy.sha.as_str(), B);
    assert_eq!(deploy.previous_sha.as_str(), A);
    assert_eq!(deploy.scope, DeployScope::Backend);
    assert_eq!(deploy.at_unix, 1_764_151_200);
}

#[test]
fn t35_관찰을_통과한_full_배포는_backend_이미지_되돌리기로_낸다() {
    let at = "2025-11-26T10:00:00Z";
    let rows = vec![
        row("2025-11-26T09:00:00Z", A, "success", "backend"),
        row(at, B, "pending-approval", "full"),
        row(at, B, "approval-running", "full"),
        row(at, B, "observing", "full"),
        row(at, B, "success", "full"),
    ];
    let deploy = deploy_from(&rows).unwrap();
    assert_eq!(deploy.sha.as_str(), B);
    assert_eq!(deploy.previous_sha.as_str(), A);
    assert_eq!(deploy.scope, DeployScope::Backend);
}

fn info_from(rows: &[String]) -> Option<DeployInfo> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.tsv");
    fs::write(&path, rows.join("\n") + "\n").unwrap();
    deploy_info(&path)
}

fn timed_release(sha: &str) -> Vec<String> {
    vec![
        row("2025-11-26T01:00:00Z", sha, "deployment-running", "backend"),
        row("2025-11-26T01:02:00Z", sha, "observing", "backend"),
        row("2025-11-26T01:17:00Z", sha, "success", "backend"),
    ]
}

#[test]
fn d16_자리잡은_backend_배포는_관찰_시작_시각과_대상_이미지_가동_시간을_담는다() {
    let rows = after(
        vec![row("2025-11-26T00:00:00Z", A, "success", "backend")],
        timed_release(B),
    );

    let info = info_from(&rows).unwrap();

    assert_eq!(info.deploy.sha.as_str(), B);
    assert_eq!(info.deploy.previous_sha.as_str(), A);
    assert_eq!(info.deploy.scope, DeployScope::Backend);
    assert_eq!(info.observing_since, 1_764_118_920);
    assert!(info.settled);
    assert_eq!(info.target_ran_secs, Some(3_720));
}

#[test]
fn d16_관찰_중인_backend_배포는_자리잡지_않았고_되돌릴_대상을_미리_담는다() {
    let mut release = timed_release(B);
    release.pop();
    let rows = after(
        vec![row("2025-11-26T00:00:00Z", A, "success", "backend")],
        release,
    );

    let info = info_from(&rows).unwrap();

    assert_eq!(info.deploy.sha.as_str(), B);
    assert_eq!(info.deploy.previous_sha.as_str(), A);
    assert_eq!(info.deploy.scope, DeployScope::Backend);
    assert_eq!(info.observing_since, 1_764_118_920);
    assert!(!info.settled);
}
