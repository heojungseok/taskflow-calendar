mod common;

use std::cell::{Cell, RefCell};

use common::{Fixture, NOW, RecordingRunner};
use contract::ActionResult;
use contract::{Outcome, Trigger};
use executor::{Clock, Command, Container, Liveness, LivenessConfig};

const STARTED_LONG_AGO: &str = "2025-11-25T00:00:00.123456789Z";
const STARTED_AT: &str = "2025-11-26T00:00:00.5Z";
const STARTED_AT_UNIX: u64 = 1_764_115_200;

struct TestClock(Cell<u64>);

impl Clock for TestClock {
    fn now_unix(&self) -> u64 {
        self.0.get()
    }
}

struct FakeContainer {
    inspected: RefCell<String>,
    healthy: Cell<bool>,
}

impl FakeContainer {
    fn running_since(started_at: &str) -> Self {
        Self {
            inspected: RefCell::new(format!("true {started_at}")),
            healthy: Cell::new(false),
        }
    }
}

impl FakeContainer {
    fn set_inspect(&self, output: &str) {
        *self.inspected.borrow_mut() = output.to_owned();
    }
}

struct Harness {
    fixture: Fixture,
    container: FakeContainer,
    runner: RecordingRunner,
    clock: TestClock,
    liveness: Liveness,
}

impl Harness {
    fn new(started_at: &str, now: u64) -> Self {
        Self {
            fixture: Fixture::new(),
            container: FakeContainer::running_since(started_at),
            runner: RecordingRunner::default(),
            clock: TestClock(Cell::new(now)),
            liveness: Liveness::new(),
        }
    }

    fn tick(&mut self, healthy: bool) -> Option<ActionResult> {
        self.container.healthy.set(healthy);
        let result = self
            .liveness
            .tick(
                self.fixture.setup.paths(),
                &self.container,
                &self.runner,
                &self.clock,
            )
            .unwrap();
        self.clock.0.set(self.clock.0.get() + 10);
        result
    }

    fn advance(&self, secs: u64) {
        self.clock.0.set(self.clock.0.get() + secs);
    }

    fn restarts(&self) -> usize {
        self.runner.calls.borrow().len()
    }

    fn fail_until_restart(&mut self) -> Option<ActionResult> {
        (0..3).filter_map(|_| self.tick(false)).next()
    }
}

impl Container for FakeContainer {
    fn inspect(&self) -> Result<String, String> {
        Ok(self.inspected.borrow().clone())
    }

    fn liveness_ok(&self) -> bool {
        self.healthy.get()
    }
}

#[test]
fn three_consecutive_failures_restart_the_backend_once() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);

    assert!(harness.tick(false).is_none());
    assert!(harness.tick(false).is_none());
    let result = harness.tick(false).unwrap();

    assert_eq!(result.outcome(), &Outcome::Executed {});
    assert_eq!(result.trigger(), Some(Trigger::Liveness));
    assert!(matches!(
        harness.runner.calls.borrow().as_slice(),
        [Command::RestartBackend { .. }]
    ));
    assert_eq!(
        harness.fixture.result_file(result.request_id().as_str()),
        Some(result)
    );
}

#[test]
fn a_success_in_between_resets_the_failure_count() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);

    for healthy in [false, false, true, false, false] {
        assert!(harness.tick(healthy).is_none());
    }

    assert_eq!(harness.restarts(), 0);
    assert!(harness.tick(false).is_some());
}

#[test]
fn failures_in_the_first_30_seconds_after_start_are_ignored() {
    let mut harness = Harness::new(STARTED_AT, STARTED_AT_UNIX + 5);

    for _ in 0..3 {
        assert!(harness.tick(false).is_none());
    }
    harness.advance(30);

    assert_eq!(harness.restarts(), 0);
    assert!(harness.fail_until_restart().is_some());
}

#[test]
fn a_container_that_is_not_running_is_left_alone() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);
    for output in [
        "false 2025-11-25T00:00:00Z",
        "garbage",
        "true not-a-time",
        "",
    ] {
        harness.container.set_inspect(output);
        for _ in 0..4 {
            assert!(harness.tick(false).is_none(), "{output:?}");
        }
    }

    assert_eq!(harness.restarts(), 0);
}

#[test]
fn a_deploy_or_rollback_in_progress_blocks_the_restart() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);
    harness.fixture.write_journal(&[
        ("success", "backend", common::PREVIOUS_SHA),
        ("deployment-running", "backend", common::CURRENT_SHA),
    ]);

    for _ in 0..5 {
        assert!(harness.tick(false).is_none());
    }

    assert_eq!(harness.restarts(), 0);
}

#[test]
fn restarts_are_spaced_by_a_doubling_backoff() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);
    assert!(harness.fail_until_restart().is_some());

    harness.advance(10);
    for _ in 0..4 {
        assert!(harness.tick(false).is_none());
    }
    assert_eq!(harness.restarts(), 1, "inside the first 60 seconds");
    assert!(harness.tick(false).is_some());
    assert_eq!(harness.restarts(), 2);

    harness.advance(10);
    for _ in 0..3 {
        assert!(harness.tick(false).is_none());
    }
    assert_eq!(harness.restarts(), 2, "inside the second 120 seconds");
    harness.advance(70);
    assert!(harness.tick(false).is_some());
    assert_eq!(harness.restarts(), 3);
}

#[test]
fn three_restarts_in_30_minutes_stop_further_restarts_and_say_so_once() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);
    for _ in 0..3 {
        assert!(harness.fail_until_restart().is_some());
        harness.advance(300);
    }

    let stopped = harness.fail_until_restart().unwrap();

    assert!(matches!(stopped.outcome(), Outcome::Rejected { .. }));
    assert_eq!(stopped.trigger(), Some(Trigger::Liveness));
    for _ in 0..10 {
        assert!(harness.tick(false).is_none());
    }
    assert_eq!(harness.restarts(), 3);
}

#[test]
fn a_restart_failure_is_reported_with_the_liveness_trigger() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);
    harness.runner.failure = Some("docker".to_owned());

    let result = harness.fail_until_restart().unwrap();

    assert_eq!(
        result.outcome(),
        &Outcome::Failed {
            reason: "docker".to_owned()
        }
    );
    assert_eq!(result.trigger(), Some(Trigger::Liveness));
}

#[test]
fn the_restart_limit_survives_a_restart_of_the_watcher() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);
    for _ in 0..3 {
        assert!(harness.fail_until_restart().is_some());
        harness.advance(300);
    }
    harness.liveness = Liveness::new();

    let stopped = harness.fail_until_restart().unwrap();

    assert!(matches!(stopped.outcome(), Outcome::Rejected { .. }));
    assert_eq!(harness.restarts(), 3);
}

fn write_history(harness: &Harness, body: &str) {
    std::fs::write(harness.fixture.path("state/liveness-restarts"), body).unwrap();
}

fn read_history(harness: &Harness) -> String {
    std::fs::read_to_string(harness.fixture.path("state/liveness-restarts")).unwrap()
}

#[test]
fn an_unreadable_restart_history_stops_restarts_and_says_so_once() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);
    write_history(&harness, "garbage\n");

    let stopped = harness.fail_until_restart().unwrap();

    assert!(matches!(stopped.outcome(), Outcome::Rejected { .. }));
    for _ in 0..6 {
        assert!(harness.tick(false).is_none());
    }
    assert_eq!(harness.restarts(), 0);
    assert_eq!(read_history(&harness), "garbage\n");
}

#[test]
fn restart_records_from_the_future_are_dropped() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);
    let future = NOW + 100;
    write_history(&harness, &format!("{future}\n{future}\n{future}\n"));

    let result = harness.fail_until_restart().unwrap();

    assert_eq!(result.outcome(), &Outcome::Executed {});
    assert_eq!(harness.restarts(), 1);
    assert_eq!(read_history(&harness).lines().count(), 1);
}

#[test]
fn the_restart_history_is_written_without_leaving_temporary_files() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);

    harness.fail_until_restart().unwrap();

    let entries: Vec<_> = std::fs::read_dir(harness.fixture.path("state"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with(".tmp"))
        .collect();
    assert!(entries.is_empty(), "{entries:?}");
}

#[test]
fn a_recovered_backend_lifts_the_stop_once_the_window_has_passed() {
    let mut harness = Harness::new(STARTED_LONG_AGO, NOW);
    for _ in 0..3 {
        assert!(harness.fail_until_restart().is_some());
        harness.advance(300);
    }
    assert!(harness.fail_until_restart().is_some());
    assert_eq!(harness.restarts(), 3);

    assert!(harness.tick(true).is_none());
    harness.advance(31 * 60);

    assert!(harness.fail_until_restart().is_some());
    assert_eq!(harness.restarts(), 4);
}

#[test]
fn liveness_mode_needs_no_totp_secret_or_rollback_program() {
    let full = [
        ("EXECUTOR_RESULTS_DIR", "/r"),
        ("EXECUTOR_STATE_DIR", "/s"),
        ("EXECUTOR_DEPLOY_STATE_DIR", "/d"),
        ("EXECUTOR_RESTART_PROGRAM", "/restart.sh"),
    ];
    let lookup = |pairs: Vec<(&'static str, &'static str)>| {
        move |key: &str| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_owned())
        }
    };

    let config = LivenessConfig::from_lookup(lookup(full.to_vec())).unwrap();

    assert_eq!(config.backend_container, "taskflow-public-backend-1");
    assert_eq!(config.docker_program.to_str(), Some("docker"));
    for missing in 0..full.len() {
        let mut pairs = full.to_vec();
        let (name, _) = pairs.remove(missing);
        let error = LivenessConfig::from_lookup(lookup(pairs)).err().unwrap();
        assert!(error.contains(name), "{error}");
    }
}
