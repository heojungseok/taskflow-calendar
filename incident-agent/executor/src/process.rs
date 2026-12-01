use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{self, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use contract::{RevertPr, RevertPrUrl};

use crate::TOTP_SECRET_KEY;

const POLL_INTERVAL: Duration = Duration::from_millis(200);
const MAX_OUTPUT_BYTES: u64 = 64 * 1024;
const REVERT_PR_MARKER: &str = "REVERT_PR_URL=";

fn echo(text: &str) {
    let _ = io::stdout().write_all(text.as_bytes());
}

pub(crate) fn parse_revert_pr(output: &str) -> Option<RevertPr> {
    let last = output.lines().rev().find(|line| !line.trim().is_empty())?;
    let value = last.strip_prefix(REVERT_PR_MARKER)?;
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

pub(crate) fn run_with_timeout(
    program: &Path,
    args: &[&str],
    timeout: Duration,
) -> Result<String, String> {
    run_command(program, args, timeout, true)
}

pub(crate) fn run_quietly(
    program: &Path,
    args: &[&str],
    timeout: Duration,
) -> Result<String, String> {
    run_command(program, args, timeout, false)
}

fn run_command(
    program: &Path,
    args: &[&str],
    timeout: Duration,
    echo_output: bool,
) -> Result<String, String> {
    let mut output = tempfile::tempfile().ok();
    let stdout = output
        .as_ref()
        .and_then(|file| file.try_clone().ok())
        .map_or_else(Stdio::inherit, Stdio::from);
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
            let tail = output.as_mut().map(read_tail).unwrap_or_default();
            if echo_output {
                echo(&tail);
            }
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
            if echo_output {
                echo(&output.as_mut().map(read_tail).unwrap_or_default());
            }
            return Err(format!("command timed out after {}s", timeout.as_secs()));
        }
        thread::sleep(POLL_INTERVAL);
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
    fn a_report_line_that_is_not_the_last_line_is_ignored() {
        let output = format!("REVERT_PR_URL={PR_URL}\nno more reports\n");

        assert_eq!(parse_revert_pr(&output), None);
        assert!(parse_revert_pr(&format!("REVERT_PR_URL={PR_URL}\n\n  \n")).is_some());
    }

    #[test]
    fn only_the_last_report_line_counts() {
        let output = format!("REVERT_PR_URL={PR_URL}\nREVERT_PR_URL=none\n");

        assert_eq!(parse_revert_pr(&output), Some(RevertPr::NotCreated {}));
    }
}
