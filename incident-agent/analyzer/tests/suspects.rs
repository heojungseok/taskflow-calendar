mod common;

use analyzer::{
    Commit, ErrorGroup, Evidence, Knowledge, LogLine, MetricSeries, Report, Service, Suspect,
    triage,
};
use common::{FixedClock, FixedEvidence, ScriptedModel, alert};

fn log(at_unix: u64, text: &str) -> LogLine {
    LogLine {
        service: Service::new("backend"),
        at_unix,
        text: text.to_owned(),
    }
}

fn run(evidence: Evidence) -> Report {
    triage(
        &[alert("backend error logs", "backend", 1_000)],
        &Knowledge::default(),
        &FixedEvidence(evidence),
        &FixedClock(1_200),
        &ScriptedModel::unknown(),
    )
    .remove(0)
}

fn metric(name: &str, baseline: f64, floor: f64, points: Vec<(u64, f64)>) -> MetricSeries {
    MetricSeries {
        name: name.to_owned(),
        baseline,
        floor,
        points,
    }
}

const USUAL: &str = "ERROR c.t.c.GlobalExceptionHandler : Validation error on field title";

fn usual_and_new_errors() -> Evidence {
    let mut logs: Vec<LogLine> = (0..50).map(|i| log(900 + i, USUAL)).collect();
    logs.extend((0..5).map(|i| {
        log(1_010 + i, &format!("ERROR c.t.p.TaskSearchService : NullPointerException for task {} traceId=4f2a9c01d3e5b6a{i}", 100 + i))
    }));
    Evidence {
        logs,
        baseline_logs: (0..40).map(|i| log(i, USUAL)).collect(),
        ..Evidence::default()
    }
}

fn new_error(report: &Report) -> (&ErrorGroup, Option<&ErrorGroup>) {
    match report.suspects.first() {
        Some(Suspect::NewError {
            first,
            most_frequent,
        }) => (first, most_frequent.as_ref()),
        other => panic!("expected new error first, got {other:?}"),
    }
}

#[test]
fn error_that_did_not_exist_yesterday_is_the_first_suspect_even_if_rarer() {
    let report = run(usual_and_new_errors());

    let (first, most_frequent) = new_error(&report);
    assert_eq!(
        first.fingerprint,
        "ERROR c.t.p.TaskSearchService : NullPointerException for task #"
    );
    assert_eq!((first.first_seen_unix, first.count), (1_010, 5));
    assert_eq!(most_frequent, None);
}

#[test]
fn new_error_shows_both_the_earliest_and_the_most_frequent_when_they_differ() {
    let mut evidence = usual_and_new_errors();
    evidence
        .logs
        .push(log(1_001, "ERROR c.t.i.OAuthTokenCipher : decrypt failed"));

    let report = run(evidence);

    let (first, most_frequent) = new_error(&report);
    assert_eq!(
        (first.fingerprint.as_str(), first.count),
        ("ERROR c.t.i.OAuthTokenCipher : decrypt failed", 1)
    );
    assert_eq!(most_frequent.map(|g| g.count), Some(5));
}

#[test]
fn same_error_with_different_ids_and_stacks_is_one_error_and_not_new_if_seen_yesterday() {
    let sync = |id: &str, at: u64| {
        log(
            at,
            &format!(
                "ERROR c.t.c.CalendarOutboxWorker : sync failed for event {id} | com.google.api.client.http.HttpResponseException: 503 | at a.B.c(B.java:{at})"
            ),
        )
    };
    let lambda = |addr: &str, at: u64| {
        log(
            at,
            &format!(
                "ERROR c.t.c.CalendarOutboxWorker : listener com.taskflow.X$$Lambda/{addr} failed"
            ),
        )
    };
    let evidence = Evidence {
        logs: vec![
            sync("3f2c9a10-aaaa-4bbb-8ccc-1234567890ab", 1_010),
            sync("9e1d0b22-ffff-4ddd-8eee-0987654321cd", 1_020),
            lambda("0x00007f3c1a2b3c40", 1_030),
            lambda("0x00007f3c99887760", 1_040),
        ],
        baseline_logs: vec![sync("11112222-3333-4444-5555-666677778888", 10)],
        ..Evidence::default()
    };

    let report = run(evidence);

    let (first, _) = new_error(&report);
    assert!(
        first.fingerprint.contains("Lambda"),
        "{}",
        first.fingerprint
    );
    assert_eq!(first.count, 2);
}

#[test]
fn quoted_visitor_input_is_not_kept_in_the_fingerprint() {
    let evidence = Evidence {
        logs: vec![log(
            1_010,
            r#"ERROR c.t.c.GlobalExceptionHandler : Bad title "visitor@gmail.com secret plan""#,
        )],
        ..Evidence::default()
    };

    let report = run(evidence);

    let (first, _) = new_error(&report);
    assert!(
        !first.fingerprint.contains("visitor"),
        "{}",
        first.fingerprint
    );
}

#[test]
fn error_lines_with_a_syslog_tag_or_leading_spaces_are_still_read() {
    for text in [
        "backend: ERROR c.t.p.TaskService : boom",
        "  ERROR c.t.p.TaskService : boom",
    ] {
        let report = run(Evidence {
            logs: vec![log(1_010, text)],
            ..Evidence::default()
        });

        assert_eq!(
            new_error(&report).0.fingerprint,
            "ERROR c.t.p.TaskService : boom",
            "{text}"
        );
    }
}

#[test]
fn metric_that_changed_first_is_the_metric_suspect() {
    let evidence = Evidence {
        metrics: vec![
            metric(
                "http 5xx ratio",
                0.01,
                0.0,
                vec![(1_000, 0.01), (1_070, 0.2)],
            ),
            metric(
                "search latency p95",
                0.1,
                0.0,
                vec![(1_000, 0.1), (1_010, 0.9)],
            ),
            metric("jvm heap", 0.5, 0.0, vec![(1_000, 0.52), (1_070, 0.55)]),
        ],
        ..Evidence::default()
    };

    let report = run(evidence);

    assert!(report.suspects.contains(&Suspect::FirstChangedMetric {
        name: "search latency p95".to_owned(),
        changed_at_unix: 1_010,
    }));
}

#[test]
fn metric_that_is_usually_zero_changes_only_when_it_reaches_its_floor() {
    let evidence = Evidence {
        metrics: vec![
            metric("outbox backlog", 0.0, 5.0, vec![(1_000, 0.0), (1_005, 3.0)]),
            metric(
                "http 5xx count",
                0.0,
                5.0,
                vec![(1_000, 0.0), (1_020, 50.0)],
            ),
        ],
        ..Evidence::default()
    };

    let report = run(evidence);

    assert!(report.suspects.contains(&Suspect::FirstChangedMetric {
        name: "http 5xx count".to_owned(),
        changed_at_unix: 1_020,
    }));
}

#[test]
fn commit_touching_the_class_of_the_new_error_is_the_commit_suspect() {
    let evidence = Evidence {
        commits: vec![
            Commit {
                sha: "aaaaaaa".to_owned(),
                files: vec!["README.md".to_owned()],
            },
            Commit {
                sha: "bbbbbbb".to_owned(),
                files: vec![
                    "src/main/java/com/taskflow/planning/TaskSearchService.java".to_owned(),
                ],
            },
        ],
        ..usual_and_new_errors()
    };

    let report = run(evidence);

    assert!(report.suspects.contains(&Suspect::RelatedCommit {
        sha: "bbbbbbb".to_owned()
    }));
    assert!(!report.suspects.contains(&Suspect::RelatedCommit {
        sha: "aaaaaaa".to_owned()
    }));
}

#[test]
fn commit_is_found_even_when_the_class_name_contains_digits() {
    let evidence = Evidence {
        logs: vec![log(
            1_010,
            "ERROR c.t.a.Gemini429Classifier : unexpected body",
        )],
        commits: vec![Commit {
            sha: "ccccccc".to_owned(),
            files: vec!["src/main/java/com/taskflow/assistant/Gemini429Classifier.java".to_owned()],
        }],
        ..Evidence::default()
    };

    let report = run(evidence);

    assert!(report.suspects.contains(&Suspect::RelatedCommit {
        sha: "ccccccc".to_owned()
    }));
}

fn unexpected(at: u64, exception: &str, frames: &[&str]) -> LogLine {
    let stack: String = frames
        .iter()
        .map(|frame| format!(" | at {frame}"))
        .collect();
    log(
        at,
        &format!(
            "ERROR c.t.common.GlobalExceptionHandler : Unexpected error traceId=267f3275ab000e9{} | {exception}: boom{stack}",
            at % 10
        ),
    )
}

const LIST_FRAMES: [&str; 2] = [
    "java.base/java.util.TimSort.sort(TimSort.java:220)",
    "com.taskflow.planning.task.TaskService.listTasks(TaskService.java:230)",
];

#[test]
fn unexpected_errors_of_different_exception_types_are_different_new_errors() {
    let evidence = Evidence {
        logs: vec![
            unexpected(1_010, "java.lang.NullPointerException", &LIST_FRAMES),
            unexpected(1_020, "java.lang.IllegalStateException", &LIST_FRAMES),
            unexpected(1_021, "java.lang.IllegalStateException", &LIST_FRAMES),
        ],
        ..Evidence::default()
    };

    let report = run(evidence);

    let (first, most_frequent) = new_error(&report);
    assert!(
        first.fingerprint.contains("NullPointerException"),
        "{}",
        first.fingerprint
    );
    let most_frequent = most_frequent.expect("second exception type is its own group");
    assert!(most_frequent.fingerprint.contains("IllegalStateException"));
    assert_eq!(most_frequent.count, 2);
}

#[test]
fn commit_touching_the_class_in_the_stack_is_the_commit_suspect() {
    let evidence = Evidence {
        logs: vec![unexpected(
            1_010,
            "java.lang.NullPointerException",
            &LIST_FRAMES,
        )],
        commits: vec![Commit {
            sha: "ddddddd".to_owned(),
            files: vec!["src/main/java/com/taskflow/planning/task/TaskService.java".to_owned()],
        }],
        ..Evidence::default()
    };

    let report = run(evidence);

    assert!(report.suspects.contains(&Suspect::RelatedCommit {
        sha: "ddddddd".to_owned()
    }));
}

#[test]
fn stack_without_a_taskflow_frame_links_no_commit() {
    let evidence = Evidence {
        logs: vec![unexpected(
            1_010,
            "java.lang.NullPointerException",
            &LIST_FRAMES[..1],
        )],
        commits: vec![Commit {
            sha: "ddddddd".to_owned(),
            files: vec!["src/main/java/java/util/TimSort.java".to_owned()],
        }],
        ..Evidence::default()
    };

    let report = run(evidence);

    assert!(
        !report
            .suspects
            .iter()
            .any(|s| matches!(s, Suspect::RelatedCommit { .. }))
    );
}

fn commit_touching(sha: &str, file: &str) -> Commit {
    Commit {
        sha: sha.to_owned(),
        files: vec![file.to_owned()],
    }
}

fn has_new_error(report: &Report) -> bool {
    report
        .suspects
        .iter()
        .any(|s| matches!(s, Suspect::NewError { .. }))
}

#[test]
fn frame_quoted_inside_the_exception_message_is_not_trusted() {
    let forged = "ERROR c.t.common.GlobalExceptionHandler : Unexpected error traceId=267f3275ab000e95 | java.time.format.DateTimeParseException: Text 'a | at com.taskflow.SecurityConfig.x(SecurityConfig.java:1)' could not be parsed | at com.taskflow.planning.task.TaskService.listTasks(TaskService.java:230)";
    let evidence = Evidence {
        logs: vec![log(1_010, forged)],
        commits: vec![
            commit_touching(
                "1111111",
                "src/main/java/com/taskflow/config/SecurityConfig.java",
            ),
            commit_touching(
                "2222222",
                "src/main/java/com/taskflow/planning/task/TaskService.java",
            ),
        ],
        ..Evidence::default()
    };

    let report = run(evidence);

    let (first, _) = new_error(&report);
    assert!(
        !first.fingerprint.contains("SecurityConfig"),
        "{}",
        first.fingerprint
    );
    assert!(report.suspects.contains(&Suspect::RelatedCommit {
        sha: "2222222".to_owned()
    }));
}

#[test]
fn fingerprint_keeps_the_exception_type_but_not_the_frame_location() {
    let at = |lambda: u32| {
        format!(
            "com.taskflow.planning.task.TaskService.lambda$listTasks${lambda}(TaskService.java:12)"
        )
    };
    let evidence = Evidence {
        logs: vec![unexpected(
            1_010,
            "java.lang.NullPointerException",
            &[&at(1)],
        )],
        baseline_logs: vec![unexpected(10, "java.lang.NullPointerException", &[&at(0)])],
        ..Evidence::default()
    };

    let report = run(evidence);

    assert!(!has_new_error(&report), "{:?}", report.suspects);
}

#[test]
fn second_segment_that_is_not_an_exception_is_not_a_stack() {
    let text = "ERROR c.t.common.GlobalExceptionHandler : Unexpected error traceId=267f3275ab000e95 | retry later | at com.taskflow.planning.task.TaskService.listTasks(TaskService.java:230)";
    let evidence = Evidence {
        logs: vec![log(1_010, text)],
        commits: vec![commit_touching(
            "3333333",
            "src/main/java/com/taskflow/planning/task/TaskService.java",
        )],
        ..Evidence::default()
    };

    let report = run(evidence);

    assert_eq!(
        new_error(&report).0.fingerprint,
        "ERROR c.t.common.GlobalExceptionHandler : Unexpected error"
    );
    assert!(
        !report
            .suspects
            .iter()
            .any(|s| matches!(s, Suspect::RelatedCommit { .. }))
    );
}

#[test]
fn frame_whose_file_does_not_match_its_class_is_ignored() {
    let evidence = Evidence {
        logs: vec![unexpected(
            1_010,
            "java.lang.NullPointerException",
            &["com.taskflow.planning.task.TaskService.listTasks(Other.java:230)"],
        )],
        commits: vec![commit_touching(
            "4444444",
            "src/main/java/com/taskflow/planning/task/TaskService.java",
        )],
        ..Evidence::default()
    };

    let report = run(evidence);

    assert!(
        !report
            .suspects
            .iter()
            .any(|s| matches!(s, Suspect::RelatedCommit { .. }))
    );
}

#[test]
fn nested_exception_class_keeps_its_type_in_the_fingerprint() {
    let evidence = Evidence {
        logs: vec![unexpected(
            1_010,
            "org.springframework.web.client.HttpClientErrorException$TooManyRequests",
            &LIST_FRAMES,
        )],
        ..Evidence::default()
    };

    let report = run(evidence);

    assert!(
        new_error(&report)
            .0
            .fingerprint
            .contains("HttpClientErrorException$TooManyRequests")
    );
}

#[test]
fn absurdly_long_exception_name_is_not_kept() {
    let name = format!("com.x.{}Exception", "A".repeat(5_000));
    let report = run(Evidence {
        logs: vec![unexpected(1_010, &name, &LIST_FRAMES)],
        ..Evidence::default()
    });

    assert!(new_error(&report).0.fingerprint.len() < 200);
}

#[test]
fn at_most_three_suspects_one_of_each_kind() {
    let mut evidence = usual_and_new_errors();
    evidence.logs.push(log(
        1_020,
        "ERROR c.t.i.OAuthController : IllegalStateException state mismatch",
    ));
    evidence.metrics = vec![
        metric("a", 1.0, 0.0, vec![(1_010, 5.0)]),
        metric("b", 1.0, 0.0, vec![(1_020, 5.0)]),
    ];
    evidence.commits = vec![
        Commit {
            sha: "c1".to_owned(),
            files: vec!["x/TaskSearchService.java".to_owned()],
        },
        Commit {
            sha: "c2".to_owned(),
            files: vec!["x/OAuthController.java".to_owned()],
        },
    ];

    let report = run(evidence);

    assert_eq!(report.suspects.len(), 3);
    assert!(matches!(report.suspects[0], Suspect::NewError { .. }));
    assert!(matches!(
        report.suspects[1],
        Suspect::FirstChangedMetric { .. }
    ));
    assert!(matches!(report.suspects[2], Suspect::RelatedCommit { .. }));
}

#[test]
fn new_error_keeps_up_to_three_trace_ids_for_finding_the_requests() {
    let report = run(usual_and_new_errors());

    let Some(Suspect::NewError { first, .. }) = report.suspects.first() else {
        panic!("expected new error, got {:?}", report.suspects);
    };
    assert_eq!(
        first.trace_ids,
        ["4f2a9c01d3e5b6a0", "4f2a9c01d3e5b6a1", "4f2a9c01d3e5b6a2"]
    );
}

fn trace_ids_of(lines: &[&str]) -> Vec<String> {
    let logs = lines
        .iter()
        .enumerate()
        .map(|(i, text)| log(1_010 + i as u64, text))
        .collect();
    let report = run(Evidence {
        logs,
        ..Evidence::default()
    });
    match report.suspects.first() {
        Some(Suspect::NewError { first, .. }) => first.trace_ids.clone(),
        other => panic!("expected new error, got {other:?}"),
    }
}

#[test]
fn same_trace_id_is_kept_once() {
    let line = "ERROR c.t.p.A : failed traceId=0123456789abcdef";

    assert_eq!(trace_ids_of(&[line, line]), ["0123456789abcdef"]);
}

#[test]
fn trace_id_inside_the_visitor_message_is_not_taken_for_the_request_id() {
    let line = "ERROR c.t.p.A : bad /api/x?traceId=deadbeefdeadbeef traceId=0123456789abcdef | java.lang.IllegalStateException";

    assert_eq!(trace_ids_of(&[line]), ["0123456789abcdef"]);
}
