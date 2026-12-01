use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod process;

use contract::{Outcome, RevertPr};
use executor::{
    Clock, Command, CommandRunner, Container, Liveness, LivenessConfig, Setup, execute,
};

const TOTP_SECRET_KEY: &str = "EXECUTOR_TOTP_SECRET";
const MAX_REQUESTS_PER_RUN: usize = 10;
const RESTART_TIMEOUT: Duration = Duration::from_secs(120);
const ROLLBACK_TIMEOUT: Duration = Duration::from_secs(900);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const PROBE_INTERVAL: Duration = Duration::from_secs(10);
const LIVENESS_URL: &str = "http://127.0.0.1:9091/actuator/health/liveness";

struct SystemClock;

impl Clock for SystemClock {
    fn now_unix(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs())
    }
}

struct SystemCommandRunner {
    restart_program: PathBuf,
    rollback_program: Option<PathBuf>,
}

impl CommandRunner for SystemCommandRunner {
    fn run(&self, command: &Command) -> Result<Option<RevertPr>, String> {
        match command {
            Command::RestartBackend { .. } => {
                process::run_with_timeout(&self.restart_program, &[], RESTART_TIMEOUT).map(|_| None)
            }
            Command::RollbackBackend {
                observed, target, ..
            } => {
                let program = self
                    .rollback_program
                    .as_ref()
                    .ok_or_else(|| "rollback program is not configured".to_owned())?;
                process::run_with_timeout(
                    program,
                    &[observed.as_str(), target.as_str()],
                    ROLLBACK_TIMEOUT,
                )
                .map(|output| process::parse_revert_pr(&output))
            }
        }
    }
}

struct DockerContainer {
    docker: PathBuf,
    name: String,
}

impl Container for DockerContainer {
    fn inspect(&self) -> Result<String, String> {
        let format = "{{.State.Running}} {{.State.StartedAt}}";
        process::run_quietly(
            &self.docker,
            &["inspect", "--format", format, &self.name],
            PROBE_TIMEOUT,
        )
    }

    fn liveness_ok(&self) -> bool {
        let args = [
            "exec",
            &self.name,
            "curl",
            "--fail",
            "--silent",
            LIVENESS_URL,
        ];
        process::run_quietly(&self.docker, &args, PROBE_TIMEOUT).is_ok()
    }
}

fn required(key: &str) -> Result<String, String> {
    env::var(key).map_err(|_| format!("{key} is not set"))
}

fn outcome_name(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Executed {} => "executed",
        Outcome::Rejected { .. } => "rejected",
        Outcome::Failed { .. } => "failed",
    }
}

fn pending_requests(requests_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(requests_dir)
        .map_err(|error| format!("could not read requests dir: {}", error.kind()))?;
    let mut requests: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".json") && !name.starts_with('.'))
        })
        .collect();
    requests.sort();
    requests.truncate(MAX_REQUESTS_PER_RUN);
    Ok(requests)
}

fn quarantine(request: &Path, quarantine_dir: &Path) {
    let name = request.file_name().unwrap_or_default();
    let moved = fs::create_dir_all(quarantine_dir)
        .and_then(|()| fs::rename(request, quarantine_dir.join(name)));
    if let Err(error) = moved {
        eprintln!("could not quarantine {:?}: {}", request, error.kind());
    }
}

fn handle(
    request: &Path,
    setup: &Setup,
    runner: &SystemCommandRunner,
    quarantine_dir: &Path,
) -> bool {
    match execute(request, setup, runner, &SystemClock) {
        Ok(result) => {
            println!(
                "request {:?} {}",
                result.request_id().as_str(),
                outcome_name(result.outcome())
            );
            if fs::remove_file(request).is_err() {
                quarantine(request, quarantine_dir);
            }
            true
        }
        Err(error) => {
            eprintln!("request {:?} not handled: {}", request, error.kind());
            quarantine(request, quarantine_dir);
            false
        }
    }
}

fn setup_and_runner() -> Result<(Setup, SystemCommandRunner), String> {
    let setup = Setup::new(
        PathBuf::from(required("EXECUTOR_RESULTS_DIR")?),
        PathBuf::from(required("EXECUTOR_STATE_DIR")?),
        PathBuf::from(required("EXECUTOR_DEPLOY_STATE_DIR")?),
        &required(TOTP_SECRET_KEY)?,
    )?;
    let runner = SystemCommandRunner {
        restart_program: PathBuf::from(required("EXECUTOR_RESTART_PROGRAM")?),
        rollback_program: Some(PathBuf::from(required("EXECUTOR_ROLLBACK_PROGRAM")?)),
    };
    Ok((setup, runner))
}

fn watch_liveness() -> Result<bool, String> {
    let config = LivenessConfig::from_lookup(|key| env::var(key).ok())?;
    let runner = SystemCommandRunner {
        restart_program: config.restart_program,
        rollback_program: None,
    };
    let container = DockerContainer {
        docker: config.docker_program,
        name: config.backend_container,
    };
    let mut liveness = Liveness::new();
    loop {
        match liveness.tick(&config.paths, &container, &runner, &SystemClock) {
            Ok(Some(result)) => println!(
                "liveness {:?} {}",
                result.request_id().as_str(),
                outcome_name(result.outcome())
            ),
            Ok(None) => {}
            Err(error) => eprintln!("liveness tick failed: {}", error.kind()),
        }
        thread::sleep(PROBE_INTERVAL);
    }
}

fn run() -> Result<bool, String> {
    if env::args().nth(1).as_deref() == Some("liveness") {
        return watch_liveness();
    }
    let requests_dir = PathBuf::from(required("EXECUTOR_REQUESTS_DIR")?);
    let state_dir = PathBuf::from(required("EXECUTOR_STATE_DIR")?);
    let (setup, runner) = setup_and_runner()?;
    let quarantine = state_dir.join("unhandled");
    let mut all_handled = true;
    for request in pending_requests(&requests_dir)? {
        all_handled &= handle(&request, &setup, &runner, &quarantine);
    }
    Ok(all_handled)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
