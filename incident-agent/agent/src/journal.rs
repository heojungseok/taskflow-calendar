use std::path::Path;

use incident::{Deploy, DeployScope};

use crate::rfc3339;

const SCOPES: [&str; 4] = ["frontend", "backend", "full", "migration"];

fn scope_of(text: &str) -> Option<DeployScope> {
    match text {
        "frontend" => Some(DeployScope::Frontend),
        "backend" => Some(DeployScope::Backend),
        "full" => Some(DeployScope::Full),
        "migration" => Some(DeployScope::Migration),
        _ => None,
    }
}

pub(crate) fn last_deploy(path: &Path) -> Option<Deploy> {
    let journal = journal::read(path).ok()?;
    let last = journal.last_success_in(&SCOPES)?;
    let scope = scope_of(&last.scope)?;
    let at_unix = rfc3339::parse_unix(&last.time)?;
    let image_scope = matches!(scope, DeployScope::Backend | DeployScope::Full);
    let rollback = journal.rollback().filter(|_| image_scope);
    // incident의 flow_alerts는 Backend일 때만 되돌리기를 제안하므로, 여기서 Backend는 backend 이미지 되돌리기가 가능하다는 뜻이다(full 배포 포함).
    let (scope, previous_sha) = match (scope, rollback) {
        (_, Some(rollback)) => (DeployScope::Backend, rollback.target),
        (DeployScope::Backend, None) => (DeployScope::Full, last.sha.clone()),
        (other, None) => (other, last.sha.clone()),
    };
    Some(Deploy {
        sha: last.sha,
        previous_sha,
        scope,
        at_unix,
    })
}

#[cfg(test)]
mod tests {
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
        let agent_at = |hour: u32, state: &str| {
            row(&format!("2025-11-26T{hour:02}:30:00Z"), C, state, "agent")
        };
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
            ("migration", DeployScope::Migration),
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
}
