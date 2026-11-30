use std::env;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use contract::{Outcome, RevertPr, RevertPrUrl};
use executor::{Clock, Command, CommandRunner, Setup, execute};

const TOTP_SECRET_KEY: &str = "EXECUTOR_TOTP_SECRET";
const MAX_REQUESTS_PER_RUN: usize = 10;
const RESTART_TIMEOUT: Duration = Duration::from_secs(120);
const ROLLBACK_TIMEOUT: Duration = Duration::from_secs(900);
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const MAX_OUTPUT_BYTES: u64 = 64 * 1024;
const REVERT_PR_MARKER: &str = "REVERT_PR_URL=";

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
    rollback_program: PathBuf,
}

impl CommandRunner for SystemCommandRunner {
    fn run(&self, command: &Command) -> Result<Option<RevertPr>, String> {
        match command {
            Command::RestartBackend { .. } => {
                run_with_timeout(&self.restart_program, &[], RESTART_TIMEOUT).map(|_| None)
            }
            Command::RollbackBackend {
                observed, target, ..
            } => run_with_timeout(
                &self.rollback_program,
                &[observed.as_str(), target.as_str()],
                ROLLBACK_TIMEOUT,
            )
            .map(|output| parse_revert_pr(&output)),
        }
    }
}

fn parse_revert_pr(output: &str) -> Option<RevertPr> {
    let value = output
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix(REVERT_PR_MARKER))?;
    let created = RevertPrUrl::try_from(value.to_owned()).ok();
    Some(match created {
        Some(url) => RevertPr::Created { url },
        None => RevertPr::NotCreated {},
    })
}

fn read_tail(file: &mut fs::File) -> String {
    let length = file.metadata().map_or(0, |metadata| metadata.len());
    let start = length.saturating_sub(MAX_OUTPUT_BYTES);
    let mut bytes = Vec::new();
    let read = file
        .seek(SeekFrom::Start(start))
        .and_then(|_| file.take(MAX_OUTPUT_BYTES).read_to_end(&mut bytes));
    if read.is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn run_with_timeout(program: &Path, args: &[&str], timeout: Duration) -> Result<String, String> {
    let mut output = tempfile::tempfile()
        .map_err(|error| format!("could not capture output: {}", error.kind()))?;
    let stdout = output
        .try_clone()
        .map_err(|error| format!("could not capture output: {}", error.kind()))?;
    let mut child = process::Command::new(program)
        .args(args)
        .env_remove(TOTP_SECRET_KEY)
        .stdout(stdout)
        .process_group(0)
        .spawn()
        .map_err(|error| format!("could not start command: {}", error.kind()))?;
    let deadline = Instant::now() + timeout;
    loop {
        let waited = child
            .try_wait()
            .map_err(|error| format!("could not wait for command: {}", error.kind()))?;
        if let Some(status) = waited {
            let tail = read_tail(&mut output);
            print!("{tail}");
            return if status.success() {
                Ok(tail)
            } else {
                Err(format!("command exited with {status}"))
            };
        }
        if Instant::now() >= deadline {
            let group = format!("-{}", child.id());
            let _ = process::Command::new("/bin/kill")
                .env_clear()
                .args(["-KILL", "--", &group])
                .status();
            let _ = child.wait();
            print!("{}", read_tail(&mut output));
            return Err(format!("command timed out after {}s", timeout.as_secs()));
        }
        thread::sleep(POLL_INTERVAL);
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

fn run() -> Result<bool, String> {
    let requests_dir = PathBuf::from(required("EXECUTOR_REQUESTS_DIR")?);
    let state_dir = PathBuf::from(required("EXECUTOR_STATE_DIR")?);
    let setup = Setup::new(
        PathBuf::from(required("EXECUTOR_RESULTS_DIR")?),
        state_dir.clone(),
        PathBuf::from(required("EXECUTOR_DEPLOY_STATE_DIR")?),
        &required(TOTP_SECRET_KEY)?,
    )?;
    let runner = SystemCommandRunner {
        restart_program: PathBuf::from(required("EXECUTOR_RESTART_PROGRAM")?),
        rollback_program: PathBuf::from(required("EXECUTOR_ROLLBACK_PROGRAM")?),
    };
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

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use contract::{RevertPr, RevertPrUrl};

    use super::{parse_revert_pr, run_with_timeout};

    const PR_URL: &str = "https://github.com/heojungseok/taskflow-calendar/pull/118";

    fn alive(pid: &str) -> bool {
        std::process::Command::new("/bin/kill")
            .args(["-0", pid])
            .status()
            .is_ok_and(|status| status.success())
    }

    #[test]
    fn command_that_outlives_its_timeout_is_stopped_with_its_children() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("child.pid");
        let script = format!("sleep 30 & echo $! > {}; wait", pid_file.display());
        let started = Instant::now();

        let result = run_with_timeout(
            Path::new("/bin/sh"),
            &["-c", &script],
            Duration::from_secs(1),
        );

        assert!(result.unwrap_err().contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(5));
        let child = std::fs::read_to_string(&pid_file).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!alive(child.trim()));
    }

    #[test]
    fn command_that_finishes_in_time_reports_its_exit_status() {
        let ok = run_with_timeout(
            Path::new("/bin/sh"),
            &["-c", "exit 0"],
            Duration::from_secs(5),
        );
        let failed = run_with_timeout(
            Path::new("/bin/sh"),
            &["-c", "exit 3"],
            Duration::from_secs(5),
        );

        assert!(ok.is_ok());
        assert!(failed.unwrap_err().contains("exit"));
    }

    #[test]
    fn command_output_is_returned_up_to_its_tail() {
        let script = "yes 0123456789 | head -c 200000; printf '\\nREVERT_PR_URL=none\\n'";

        let output = run_with_timeout(
            Path::new("/bin/sh"),
            &["-c", script],
            Duration::from_secs(5),
        )
        .unwrap();

        assert!(output.len() <= 64 * 1024);
        assert!(output.trim_end().ends_with("REVERT_PR_URL=none"));
    }

    #[test]
    fn revert_pr_report_is_read_from_the_last_marker_line() {
        let created = RevertPr::Created {
            url: RevertPrUrl::try_from(PR_URL.to_owned()).unwrap(),
        };
        let cases = [
            (
                format!("rolled back\nREVERT_PR_URL={PR_URL}\n"),
                Some(created),
            ),
            (
                "REVERT_PR_URL=none\n".to_owned(),
                Some(RevertPr::NotCreated {}),
            ),
            (
                "REVERT_PR_URL=https://evil.example/x\n".to_owned(),
                Some(RevertPr::NotCreated {}),
            ),
            (
                format!("REVERT_PR_URL={PR_URL} extra\n"),
                Some(RevertPr::NotCreated {}),
            ),
            ("rolled back\n".to_owned(), None),
            (String::new(), None),
        ];
        for (output, expected) in cases {
            assert_eq!(parse_revert_pr(&output), expected, "{output:?}");
        }
    }

    #[test]
    fn only_the_last_report_line_counts() {
        let output = format!("REVERT_PR_URL={PR_URL}\nREVERT_PR_URL=none\n");

        assert_eq!(parse_revert_pr(&output), Some(RevertPr::NotCreated {}));
    }
}
