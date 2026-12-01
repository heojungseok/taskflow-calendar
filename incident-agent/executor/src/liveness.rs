use std::fs;
use std::io::{self, Write};

use tempfile::NamedTempFile;

use contract::{ActionResult, Outcome, RequestId, Trigger};

use crate::{Clock, Command, CommandRunner, Paths, acquire_lock, journal, store};

mod config;
mod started_at;

pub use config::LivenessConfig;

const FAILURES_BEFORE_RESTART: u32 = 3;
const START_GRACE_SECS: u64 = 30;
const WINDOW_SECS: u64 = 30 * 60;
const MAX_RESTARTS_IN_WINDOW: usize = 3;
const FIRST_BACKOFF_SECS: u64 = 60;

pub trait Container {
    fn inspect(&self) -> Result<String, String>;
    fn liveness_ok(&self) -> bool;
}

pub(crate) struct AutoRestart(());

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
        paths: &Paths,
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
        self.restart(paths, runner, clock)
    }

    fn restart(
        &mut self,
        paths: &Paths,
        runner: &impl CommandRunner,
        clock: &impl Clock,
    ) -> io::Result<Option<ActionResult>> {
        let _lock = acquire_lock(paths)?;
        let now = clock.now_unix();
        if journal::restart_allowed(&paths.deploy_journal).is_err() {
            return Ok(None);
        }
        let Some(recent) = recent_restarts(paths, now)? else {
            self.halted = true;
            return stop(paths, now, "liveness restart history unreadable");
        };
        if recent.len() >= MAX_RESTARTS_IN_WINDOW {
            self.halted = true;
            return stop(
                paths,
                now,
                "auto restart stopped after 3 restarts in 30 minutes",
            );
        }
        if let Some(last) = recent.last() {
            let backoff = FIRST_BACKOFF_SECS << (recent.len() - 1);
            if now < last.saturating_add(backoff) {
                return Ok(None);
            }
        }
        record_restart(paths, recent, now)?;
        self.failures = 0;
        let command = Command::restart_unattended(&AutoRestart(()));
        let outcome = match runner.run(&command) {
            Ok(_) => Outcome::Executed {},
            Err(reason) => Outcome::Failed { reason },
        };
        publish(paths, clock.now_unix(), outcome)
    }
}

fn stop(paths: &Paths, now: u64, reason: &str) -> io::Result<Option<ActionResult>> {
    publish(
        paths,
        now,
        Outcome::Rejected {
            reason: reason.to_owned(),
        },
    )
}

fn publish(paths: &Paths, now: u64, outcome: Outcome) -> io::Result<Option<ActionResult>> {
    let id = RequestId::try_from(format!("liveness-{now}"))
        .map_err(|_| io::Error::other("invalid liveness request id"))?;
    let result = ActionResult::new(id, outcome, now).with_trigger(Trigger::Liveness);
    store::publish(paths, &result)?;
    Ok(Some(result))
}

fn recent_restarts(paths: &Paths, now: u64) -> io::Result<Option<Vec<u64>>> {
    let body = match fs::read_to_string(&paths.liveness_restarts_file) {
        Ok(body) => body,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Some(Vec::new())),
        Err(error) => return Err(error),
    };
    let mut times = Vec::new();
    for line in body.lines() {
        let Ok(at) = line.parse::<u64>() else {
            return Ok(None);
        };
        if at <= now && now - at < WINDOW_SECS {
            times.push(at);
        }
    }
    times.sort_unstable();
    Ok(Some(times))
}

fn record_restart(paths: &Paths, mut times: Vec<u64>, now: u64) -> io::Result<()> {
    times.push(now);
    let body: String = times.iter().map(|at| format!("{at}\n")).collect();
    let dir = paths
        .liveness_restarts_file
        .parent()
        .ok_or_else(|| io::Error::other("restart history has no parent"))?;
    fs::create_dir_all(dir)?;
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(body.as_bytes())?;
    temp.persist(&paths.liveness_restarts_file)
        .map_err(|error| error.error)?;
    Ok(())
}
