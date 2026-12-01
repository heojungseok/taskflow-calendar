use std::fs;
use std::io;

use contract::{ActionResult, Outcome, RequestId, Trigger};

use crate::{Clock, Command, CommandRunner, Setup, acquire_lock, journal, store};

mod started_at;

const FAILURES_BEFORE_RESTART: u32 = 3;
const START_GRACE_SECS: u64 = 30;
const WINDOW_SECS: u64 = 30 * 60;
const MAX_RESTARTS_IN_WINDOW: usize = 3;
const FIRST_BACKOFF_SECS: u64 = 60;

pub trait Container {
    fn inspect(&self) -> Result<String, String>;
    fn liveness_ok(&self) -> bool;
}

#[derive(Default)]
pub struct Liveness {
    failures: u32,
    halted: bool,
}

enum State {
    Running { started_at_unix: u64 },
    NotRunning,
}

fn state_of(container: &impl Container) -> State {
    let Ok(output) = container.inspect() else {
        return State::NotRunning;
    };
    let mut parts = output.split_whitespace();
    let (Some("true"), Some(started_at), None) = (parts.next(), parts.next(), parts.next()) else {
        return State::NotRunning;
    };
    match started_at::parse_unix(started_at) {
        Some(started_at_unix) => State::Running { started_at_unix },
        None => State::NotRunning,
    }
}

impl Liveness {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tick(
        &mut self,
        setup: &Setup,
        container: &impl Container,
        runner: &impl CommandRunner,
        clock: &impl Clock,
    ) -> io::Result<Option<ActionResult>> {
        let now = clock.now_unix();
        let State::Running { started_at_unix } = state_of(container) else {
            self.failures = 0;
            return Ok(None);
        };
        if now < started_at_unix.saturating_add(START_GRACE_SECS) {
            self.failures = 0;
            return Ok(None);
        }
        if container.liveness_ok() {
            self.failures = 0;
            self.halted = false;
            return Ok(None);
        }
        self.failures = self.failures.saturating_add(1);
        if self.failures < FAILURES_BEFORE_RESTART || self.halted {
            return Ok(None);
        }
        self.restart(setup, runner, clock)
    }

    fn restart(
        &mut self,
        setup: &Setup,
        runner: &impl CommandRunner,
        clock: &impl Clock,
    ) -> io::Result<Option<ActionResult>> {
        let _lock = acquire_lock(setup)?;
        let now = clock.now_unix();
        if journal::restart_allowed(&setup.deploy_journal).is_err() {
            return Ok(None);
        }
        let recent = recent_restarts(setup, now)?;
        if recent.len() >= MAX_RESTARTS_IN_WINDOW {
            self.halted = true;
            let reason = "auto restart stopped after 3 restarts in 30 minutes";
            return publish(
                setup,
                now,
                Outcome::Rejected {
                    reason: reason.to_owned(),
                },
            );
        }
        if let Some(last) = recent.last() {
            let backoff = FIRST_BACKOFF_SECS << (recent.len() - 1);
            if now < last.saturating_add(backoff) {
                return Ok(None);
            }
        }
        record_restart(setup, now)?;
        self.failures = 0;
        let outcome = match runner.run(&Command::RestartBackend) {
            Ok(_) => Outcome::Executed {},
            Err(reason) => Outcome::Failed { reason },
        };
        publish(setup, clock.now_unix(), outcome)
    }
}

fn publish(setup: &Setup, now: u64, outcome: Outcome) -> io::Result<Option<ActionResult>> {
    let id = RequestId::try_from(format!("liveness-{now}"))
        .map_err(|_| io::Error::other("invalid liveness request id"))?;
    let result = ActionResult::new(id, outcome, now).with_trigger(Trigger::Liveness);
    store::publish(setup, &result)?;
    Ok(Some(result))
}

fn recent_restarts(setup: &Setup, now: u64) -> io::Result<Vec<u64>> {
    let body = match fs::read_to_string(&setup.liveness_restarts_file) {
        Ok(body) => body,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut times: Vec<u64> = body
        .lines()
        .filter_map(|line| line.parse().ok())
        .filter(|at| now.saturating_sub(*at) < WINDOW_SECS)
        .collect();
    times.sort_unstable();
    Ok(times)
}

fn record_restart(setup: &Setup, now: u64) -> io::Result<()> {
    let mut times = recent_restarts(setup, now)?;
    times.push(now);
    let body: String = times.iter().map(|at| format!("{at}\n")).collect();
    fs::write(&setup.liveness_restarts_file, body)
}
