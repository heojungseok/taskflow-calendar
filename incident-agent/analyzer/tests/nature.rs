mod common;

use analyzer::{Evidence, Knowledge, LogLine, Nature, SeenPattern, Service, log_pattern, triage};
use common::{FixedClock, FixedEvidence, ScriptedModel, alert};

fn log(at_unix: u64, text: &str) -> LogLine {
    LogLine {
        service: Service::new("backend"),
        at_unix,
        text: text.to_owned(),
    }
}

fn nature_of(logs: Vec<LogLine>) -> Nature {
    nature_with_history(logs, Vec::new())
}

fn nature_with_history(logs: Vec<LogLine>, patterns: Vec<SeenPattern>) -> Nature {
    triage(
        &[alert("backend error logs", "backend", 1_000)],
        &Knowledge::default(),
        &FixedEvidence(Evidence {
            logs,
            patterns,
            ..Evidence::default()
        }),
        &FixedClock(3_000),
        &ScriptedModel::unknown(),
    )
    .remove(0)
    .nature
}

fn request_error(at_unix: u64, trace: u64) -> LogLine {
    log(
        at_unix,
        &format!(
            "ERROR c.t.p.TaskSearchService : NullPointerException traceId=4f2a9c01d3e5b6{trace:02x}"
        ),
    )
}

fn scheduled_error(at_unix: u64) -> LogLine {
    log(at_unix, "ERROR c.t.c.CalendarOutboxWorker : sync failed")
}

#[test]
fn errors_of_many_requests_crowding_together_are_a_burst() {
    let logs = (0..6).map(|i| request_error(1_000 + 7 * i, i)).collect();

    assert_eq!(nature_of(logs), Nature::Burst);
}

#[test]
fn errors_without_requests_at_a_steady_interval_are_periodic() {
    let logs = [0, 301, 599, 902]
        .into_iter()
        .map(|offset| scheduled_error(400 + offset))
        .collect();

    assert_eq!(nature_of(logs), Nature::Periodic);
}

#[test]
fn errors_without_requests_at_an_uneven_interval_are_unknown() {
    let logs = [0, 10, 400, 420]
        .into_iter()
        .map(|offset| scheduled_error(400 + offset))
        .collect();

    assert_eq!(nature_of(logs), Nature::Unknown);
}

#[test]
fn fewer_than_three_errors_are_unknown() {
    let logs = vec![request_error(1_000, 1), request_error(1_005, 2)];

    assert_eq!(nature_of(logs), Nature::Unknown);
}

#[test]
fn several_lines_of_one_scheduled_round_count_as_one_occurrence() {
    let logs = [0, 300, 601, 899]
        .into_iter()
        .flat_map(|round| [0, 2, 4].map(|spread| scheduled_error(400 + round + spread)))
        .collect();

    assert_eq!(nature_of(logs), Nature::Periodic);
}

#[test]
fn usual_errors_that_are_neither_new_nor_increased_do_not_decide_the_nature() {
    let logs: Vec<LogLine> = [0, 300, 600, 900]
        .into_iter()
        .map(|offset| scheduled_error(400 + offset))
        .collect();
    let usual = SeenPattern {
        fingerprint: log_pattern(&logs[0].text).unwrap().fingerprint,
        count_7d: 168 * 12,
    };

    assert_eq!(nature_with_history(logs, vec![usual]), Nature::Unknown);
}

#[test]
fn exactly_four_of_five_errors_from_requests_is_still_a_burst() {
    let mut four_of_five: Vec<LogLine> = (0..4).map(|i| request_error(1_000 + i, i)).collect();
    four_of_five.push(log(
        1_010,
        "ERROR c.t.p.TaskSearchService : NullPointerException",
    ));
    let mut three_of_four: Vec<LogLine> = (0..3).map(|i| request_error(1_000 + i, i)).collect();
    three_of_four.push(log(
        1_010,
        "ERROR c.t.p.TaskSearchService : NullPointerException",
    ));

    assert_eq!(nature_of(four_of_five), Nature::Burst);
    assert_eq!(nature_of(three_of_four), Nature::Unknown);
}

fn scheduled_on(thread: &str, at_unix: u64) -> LogLine {
    log(
        at_unix,
        &format!("ERROR {thread}/c.t.c.CalendarOutboxWorker : sync failed"),
    )
}

#[test]
fn errors_from_a_scheduler_thread_are_periodic_even_at_an_uneven_interval() {
    let logs = [0, 100, 400, 900]
        .into_iter()
        .map(|offset| scheduled_on("scheduling-1", 400 + offset))
        .collect();

    assert_eq!(nature_of(logs), Nature::Periodic);
}

#[test]
fn untraced_errors_from_a_request_thread_are_not_periodic_by_thread_name() {
    let logs = [0, 100, 400, 900]
        .into_iter()
        .map(|offset| scheduled_on("http-nio-8080-exec-3", 400 + offset))
        .collect();

    assert_eq!(nature_of(logs), Nature::Unknown);
}

#[test]
fn scheduler_thread_rule_needs_every_untraced_line_and_three_rounds() {
    let mixed = vec![
        scheduled_on("scheduling-1", 400),
        scheduled_on("http-nio-8080-exec-2", 500),
        scheduled_on("scheduling-1", 800),
        scheduled_on("outbox-worker", 1_300),
    ];
    let two_rounds = vec![
        scheduled_on("outbox-worker", 400),
        scheduled_on("outbox-worker", 405),
        scheduled_on("outbox-worker", 900),
    ];

    assert_eq!(nature_of(mixed), Nature::Unknown);
    assert_eq!(nature_of(two_rounds), Nature::Unknown);
}
