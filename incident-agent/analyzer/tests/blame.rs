mod common;

use analyzer::{
    Blame, Commit, Condition, DeployFacts, Evidence, Knowledge, LogLine, MetricSeries, ModelError,
    Report, Requests, SeenPattern, Service, log_pattern, triage,
};
use common::{FixedClock, FixedEvidence, ScriptedModel, alert};

const DEPLOY_SHA: &str = "e48a8e1a0ec361934fd097afaa9ddd0e48cb0c69";

fn log(at_unix: u64, text: &str) -> LogLine {
    LogLine {
        service: Service::new("backend"),
        at_unix,
        text: text.to_owned(),
    }
}

fn metric(name: &str, floor: f64, value: f64) -> MetricSeries {
    MetricSeries {
        name: name.to_owned(),
        baseline: value,
        floor,
        points: vec![(900, value), (1_100, value)],
    }
}

fn burst_from_changed_class() -> Vec<LogLine> {
    (0..5)
        .map(|i| {
            log(
                1_010 + i * 20,
                &format!(
                    "backend: ERROR http-nio-8080-exec-{i}/c.t.p.TaskSearchService : search failed traceId=4f2a9c01d3e5b6a{i} | java.lang.IllegalStateException: broken | at com.taskflow.planning.task.TaskSearchService.search(TaskSearchService.java:42)"
                ),
            )
        })
        .collect()
}

fn settled_deploy() -> DeployFacts {
    DeployFacts {
        sha: DEPLOY_SHA.to_owned(),
        observing_since_unix: 100,
        settled_at_unix: Some(1_000),
        rollbackable: true,
        target_ran_secs: Some(86_400),
        before: vec![
            metric("http_5xx_per_second", 0.05, 0.0),
            metric("http_p95_seconds", 1.0, 0.2),
            metric("backend_up", 1.0, 1.0),
        ],
    }
}

fn certain_evidence() -> Evidence {
    Evidence {
        logs: burst_from_changed_class(),
        commits: vec![Commit {
            sha: DEPLOY_SHA.to_owned(),
            files: vec![
                "src/main/java/com/taskflow/planning/task/TaskSearchService.java".to_owned(),
            ],
        }],
        metrics: vec![
            metric("pg_connection_ratio", 0.1, 0.02),
            metric("hikari_pending", 1.0, 0.0),
        ],
        deploy: Some(settled_deploy()),
        ..Evidence::default()
    }
}

fn run(evidence: Evidence) -> Report {
    run_with(evidence, &ScriptedModel::unknown())
}

fn run_with(evidence: Evidence, model: &ScriptedModel) -> Report {
    triage(
        &[alert("backend error logs", "backend", 1_000)],
        &Knowledge::default(),
        &FixedEvidence(evidence),
        &FixedClock(1_200),
        model,
    )
    .remove(0)
}

#[test]
fn d1_새_오류가_바뀐_파일에서_배포_직후_폭발하면_배포_탓이_확실하다() {
    assert_eq!(run(certain_evidence()).blame, Blame::Certain);
}

fn unmet(report: &Report) -> Vec<Condition> {
    match &report.blame {
        Blame::Ambiguous { unmet } => unmet.clone(),
        other => panic!("expected ambiguous, got {other:?}"),
    }
}

#[test]
fn d2_조건_하나라도_못_넘으면_애매이고_못_넘은_조건을_남긴다() {
    let mut other_file = certain_evidence();
    other_file.commits[0].files = vec!["frontend/src/App.tsx".to_owned()];
    let mut late = certain_evidence();
    late.deploy.as_mut().unwrap().settled_at_unix = Some(600);
    let mut unhealthy_before = certain_evidence();
    unhealthy_before.deploy.as_mut().unwrap().before[0] = metric("http_5xx_per_second", 0.05, 0.2);
    let mut untraced = certain_evidence();
    for line in &mut untraced.logs {
        let (head, rest) = line.text.split_once(" traceId=").unwrap();
        let stack = rest.split_once(" | ").unwrap().1;
        line.text = format!("{head} | {stack}");
    }
    let mut unread_before = certain_evidence();
    unread_before.deploy.as_mut().unwrap().before.clear();

    let cases = [
        (other_file, Condition::ChangedSource),
        (late, Condition::Proximity),
        (unhealthy_before, Condition::HealthyBefore),
        (untraced, Condition::Burst),
        (unread_before, Condition::HealthyBefore),
    ];
    for (evidence, condition) in cases {
        assert_eq!(unmet(&run(evidence)), vec![condition]);
    }
}

#[test]
fn r2_예전부터_있던_패턴이고_바뀐_파일과도_무관하면_배포_탓이_아니다() {
    let mut evidence = certain_evidence();
    let fingerprint = log_pattern(&evidence.logs[0].text).unwrap().fingerprint;
    evidence.patterns = vec![SeenPattern {
        fingerprint,
        count_7d: 0,
    }];
    evidence.requests = Some(Requests {
        in_window: 3,
        per_hour_7d: 10.0,
    });

    assert_eq!(run(evidence).blame, Blame::NotDeploy);
}

#[test]
fn r3_배포_관찰_전에_시작한_오류는_배포_직후가_아니다() {
    let mut evidence = certain_evidence();
    let deploy = evidence.deploy.as_mut().unwrap();
    deploy.observing_since_unix = 1_050;
    deploy.settled_at_unix = Some(1_100);

    assert_eq!(unmet(&run(evidence)), vec![Condition::Proximity]);
}

#[test]
fn r4_배포_전_5xx와_p95_중_하나라도_못_읽으면_배포_전_정상이_아니다() {
    let mut one_missing = certain_evidence();
    one_missing.deploy.as_mut().unwrap().before.remove(1);
    let mut empty_points = certain_evidence();
    empty_points.deploy.as_mut().unwrap().before[1]
        .points
        .clear();

    for evidence in [one_missing, empty_points] {
        assert_eq!(unmet(&run(evidence)), vec![Condition::HealthyBefore]);
    }
}

#[test]
fn 배포_전에_backend가_내려가_있었거나_up을_못_읽으면_배포_전_정상이_아니다() {
    let mut down = certain_evidence();
    down.deploy.as_mut().unwrap().before[2] = metric("backend_up", 1.0, 0.0);
    let mut unread = certain_evidence();
    unread.deploy.as_mut().unwrap().before.remove(2);

    for evidence in [down, unread] {
        assert_eq!(unmet(&run(evidence)), vec![Condition::HealthyBefore]);
    }
}

#[test]
fn d3_배포가_없으면_배포_탓이_아니다() {
    let mut evidence = certain_evidence();
    evidence.deploy = None;

    assert_eq!(run(evidence).blame, Blame::NotDeploy);
}

#[test]
fn d4_되돌릴_수_없는_배포면_배포_탓이_아니다() {
    let mut evidence = certain_evidence();
    evidence.deploy.as_mut().unwrap().rollbackable = false;

    assert_eq!(run(evidence).blame, Blame::NotDeploy);
}

#[test]
fn p1_관찰_중인_배포면_보류이고_근접은_충족으로_본다() {
    let mut evidence = certain_evidence();
    evidence.deploy.as_mut().unwrap().settled_at_unix = None;
    evidence.commits[0].files = vec!["frontend/src/App.tsx".to_owned()];

    assert_eq!(
        run(evidence).blame,
        Blame::Pending {
            unmet: vec![Condition::ChangedSource],
            deploy_sha: DEPLOY_SHA.to_owned(),
        }
    );
}

fn calendar_client_errors() -> Evidence {
    let mut evidence = certain_evidence();
    for line in &mut evidence.logs {
        line.text = line
            .text
            .replace("c.t.p.TaskSearchService", "c.t.c.GlobalExceptionHandler")
            .replace(
                "planning.task.TaskSearchService.search(TaskSearchService.java:42)",
                "calendarsync.google.GoogleCalendarClient.insert(GoogleCalendarClient.java:42)",
            );
    }
    evidence.commits[0].files =
        vec!["src/main/java/com/taskflow/calendarsync/google/GoogleCalendarClient.java".to_owned()];
    evidence
}

#[test]
fn d5_외부_호출_클래스에서_난_오류는_외부_의존을_배제하지_못한다() {
    assert_eq!(
        unmet(&run(calendar_client_errors())),
        vec![Condition::External]
    );
}

#[test]
fn d5_llm_실패가_먼저_바뀐_지표면_외부_의존을_배제하지_못한다() {
    let mut evidence = certain_evidence();
    evidence.metrics.push(MetricSeries {
        name: "llm_failures_5m".to_owned(),
        baseline: 0.0,
        floor: 3.0,
        points: vec![(950, 6.0)],
    });

    assert_eq!(unmet(&run(evidence)), vec![Condition::External]);
}

#[test]
fn d6_db_풀이나_메모리가_한계를_넘으면_인프라가_정상이_아니다() {
    for name in ["hikari_pending", "pg_connection_ratio"] {
        let mut evidence = certain_evidence();
        let series = evidence
            .metrics
            .iter_mut()
            .find(|s| s.name == name)
            .unwrap();
        series.points = vec![(1_050, series.floor * 3.0)];

        assert_eq!(unmet(&run(evidence)), vec![Condition::Infra], "{name}");
    }
}

fn ambiguous_evidence() -> Evidence {
    let mut evidence = certain_evidence();
    evidence.commits[0].files = vec!["frontend/src/App.tsx".to_owned()];
    evidence
}

const ANSWER_WITH_SUMMARY: &str = r#"{"cause":"검색 서비스 오류","evidence":"L1","confidence":"medium","cited_lines":[1],"deploy_summary":"새 오류가 배포 직후 시작했지만 바뀐 파일과 출처가 다르다"}"#;

#[test]
fn d8_애매하면_모델에게_못_넘은_조건과_대상_이미지_가동_시간을_주고_배포_요약을_받는다() {
    let model = ScriptedModel::answering(ANSWER_WITH_SUMMARY);

    let report = run_with(ambiguous_evidence(), &model);

    let prompt = model.prompts.borrow()[0].clone();
    assert!(prompt.contains("배포 판정: 애매"), "{prompt}");
    assert!(prompt.contains("바뀐 파일"), "{prompt}");
    assert!(prompt.contains("24시간"), "{prompt}");
    assert_eq!(
        report.deploy_summary.as_deref(),
        Some("새 오류가 배포 직후 시작했지만 바뀐 파일과 출처가 다르다")
    );
}

#[test]
fn d8_확실하면_배포_판정을_묻지_않는다() {
    let model = ScriptedModel::answering(ANSWER_WITH_SUMMARY);

    let report = run_with(certain_evidence(), &model);

    assert!(!model.prompts.borrow()[0].contains("배포 판정"));
    assert_eq!(report.deploy_summary, None);
}

#[test]
fn d9_모델이_실패하면_요약_없이_코드가_고른_못_넘은_조건이_남는다() {
    let model = ScriptedModel::failing(ModelError::Timeout);

    let report = run_with(ambiguous_evidence(), &model);

    assert_eq!(report.deploy_summary, None);
    assert_eq!(unmet(&report), vec![Condition::ChangedSource]);
}
