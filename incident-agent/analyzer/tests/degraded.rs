mod common;

use analyzer::{
    Evidence, Knowledge, LogLine, MetricSeries, Report, Service, Suspect, log_pattern, triage,
};
use common::{FixedClock, FixedEvidence, ScriptedModel, alert};

const WARN_SURGE: &str = "backend warn surge";

fn log(at_unix: u64, text: &str) -> LogLine {
    LogLine {
        service: Service::new("backend"),
        at_unix,
        text: text.to_owned(),
    }
}

fn llm_timeouts() -> Vec<LogLine> {
    (0..6)
        .map(|i| {
            log(
                1_010 + i * 30,
                &format!(
                    "backend: WARN  http-nio-8080-exec-{i}/c.t.a.s.g.LlmTaskSearchIntentParser : LLM search intent request failed. provider=ollama traceId=4f2a9c01d3e5b6a{i}"
                ),
            )
        })
        .collect()
}

fn startup_warnings() -> Vec<LogLine> {
    (0..6)
        .map(|i| {
            log(
                1_000 + i,
                "backend: WARN  main/org.hibernate.orm.deprecation : HHH90000025: PostgreSQLDialect does not need to be specified explicitly",
            )
        })
        .collect()
}

fn with_history(logs: Vec<LogLine>) -> Evidence {
    Evidence {
        logs,
        patterns: vec![analyzer::SeenPattern {
            fingerprint: "WARN c.t.p.Unrelated : something".to_owned(),
            count_7d: 1,
        }],
        ..Evidence::default()
    }
}

fn run(alerts: &[(&str, u64)], evidence: Evidence) -> Report {
    let alerts: Vec<_> = alerts
        .iter()
        .map(|(name, at)| alert(name, "backend", *at))
        .collect();
    triage(
        &alerts,
        &Knowledge::default(),
        &FixedEvidence(evidence),
        &FixedClock(1_300),
        &ScriptedModel::unknown(),
    )
    .remove(0)
}

fn p95_spike() -> MetricSeries {
    MetricSeries {
        name: "http_p95_seconds".to_owned(),
        baseline: 0.03,
        floor: 1.0,
        points: vec![(1_005, 0.03), (1_100, 3.5)],
    }
}

#[test]
fn f4_warn_급증_알림뿐이고_error도_증상_지표도_없으면_기능_저하다() {
    assert!(run(&[(WARN_SURGE, 1_000)], with_history(llm_timeouts())).degraded);
}

#[test]
fn f5_error_의심이_있으면_기능_저하가_아니다() {
    let mut logs = llm_timeouts();
    logs.push(log(
        1_100,
        "backend: ERROR http-nio-8080-exec-9/c.t.p.TaskSearchService : search failed traceId=9f2a9c01d3e5b6a0",
    ));

    let report = run(&[(WARN_SURGE, 1_000)], with_history(logs));

    assert!(!report.degraded);
}

#[test]
fn f6_처음_바뀐_지표가_5xx나_p95면_기능_저하가_아니다() {
    let mut evidence = with_history(llm_timeouts());
    evidence.metrics.push(p95_spike());

    assert!(!run(&[(WARN_SURGE, 1_000)], evidence).degraded);
}

#[test]
fn f6_다른_알림이_함께_울리면_기능_저하가_아니다() {
    let report = run(
        &[(WARN_SURGE, 1_000), ("backend 5xx", 1_000)],
        with_history(llm_timeouts()),
    );

    assert!(!report.degraded);
}

#[test]
fn f7_warn_급증_사건의_근거는_새_warn_패턴이고_기동_스레드_줄은_뺀다() {
    let mut logs = startup_warnings();
    logs.extend(llm_timeouts());

    let report = run(&[(WARN_SURGE, 1_000)], with_history(logs));

    let llm = log_pattern(&llm_timeouts()[0].text).unwrap().fingerprint;
    let startup = log_pattern(&startup_warnings()[0].text)
        .unwrap()
        .fingerprint;
    let warned: Vec<&str> = report
        .suspects
        .iter()
        .filter_map(|s| match s {
            Suspect::NewWarning { group } => Some(group.fingerprint.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(warned, vec![llm.as_str()]);
    assert!(!warned.contains(&startup.as_str()));
}

#[test]
fn f7_error_알림에서는_warn을_근거로_고르지_않는다() {
    let report = run(
        &[("backend error logs", 1_000)],
        with_history(llm_timeouts()),
    );

    assert!(!report.suspects.iter().any(|s| matches!(
        s,
        Suspect::NewWarning { .. } | Suspect::IncreasedWarning { .. }
    )));
    assert!(!report.degraded);
}

fn warned(report: &Report) -> usize {
    report
        .suspects
        .iter()
        .filter(|s| {
            matches!(
                s,
                Suspect::NewWarning { .. } | Suspect::IncreasedWarning { .. }
            )
        })
        .count()
}

#[test]
fn r3_error_알림과_함께_울린_사건에서도_warn을_근거로_고르지_않는다() {
    let report = run(
        &[(WARN_SURGE, 1_000), ("backend error logs", 1_000)],
        with_history(llm_timeouts()),
    );

    assert_eq!(warned(&report), 0);
}

#[test]
fn r1_방문자_요청_오류_warn은_근거로_고르지_않는다() {
    let logs = (0..6)
        .map(|i| {
            log(
                1_010 + i,
                &format!("backend: WARN  http-nio-8080-exec-{i}/c.t.c.GlobalExceptionHandler : Resource not found traceId=4f2a9c01d3e5b6b{i}"),
            )
        })
        .collect();

    assert_eq!(warned(&run(&[(WARN_SURGE, 1_000)], with_history(logs))), 0);
}
