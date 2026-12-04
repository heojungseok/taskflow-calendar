mod common;

use analyzer::{Evidence, Knowledge, LogLine, Nature, Service, triage};
use common::{FixedClock, FixedEvidence, ScriptedModel, alert};

fn log(at_unix: u64, text: &str) -> LogLine {
    LogLine {
        service: Service::new("backend"),
        at_unix,
        text: text.to_owned(),
    }
}

fn nature_of(logs: Vec<LogLine>) -> Nature {
    triage(
        &[alert("backend error logs", "backend", 1_000)],
        &Knowledge::default(),
        &FixedEvidence(Evidence {
            logs,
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
