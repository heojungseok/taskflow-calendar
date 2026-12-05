use std::fs;
use std::path::Path;

use contract::GitSha;

#[cfg(test)]
mod observing_tests;
#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    Unreadable,
    Malformed,
}

pub struct Success {
    pub time: String,
    pub sha: GitSha,
    pub scope: String,
}

pub struct Rollback {
    pub observed: GitSha,
    pub observed_at: String,
    pub observing_at: String,
    pub target: GitSha,
    pub target_at: String,
}

pub struct Observing {
    pub sha: GitSha,
    pub since: String,
    pub target: GitSha,
    pub target_at: String,
}

pub struct Journal {
    rows: Vec<Row>,
}

struct Row {
    time: String,
    sha: GitSha,
    status: String,
    scope: String,
}

pub fn read(path: &Path) -> Result<Journal, ReadError> {
    let body = fs::read_to_string(path).map_err(|_| ReadError::Unreadable)?;
    parse(&body)
}

pub fn parse(body: &str) -> Result<Journal, ReadError> {
    let mut rows = Vec::new();
    for line in body.lines().filter(|line| !line.is_empty()) {
        rows.push(parse_row(line)?);
    }
    rows.retain(is_runtime);
    Ok(Journal { rows })
}

fn parse_row(line: &str) -> Result<Row, ReadError> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [time, sha, status, scope, _, _] = fields[..] else {
        return Err(ReadError::Malformed);
    };
    let sha = GitSha::try_from(sha.to_owned()).map_err(|_| ReadError::Malformed)?;
    Ok(Row {
        time: time.to_owned(),
        sha,
        status: status.to_owned(),
        scope: scope.to_owned(),
    })
}

fn is_runtime(row: &Row) -> bool {
    const INFORMATIONAL: [&str; 4] = [
        "no-change",
        "ci-rejected",
        "classification-required",
        "reconciled-classification-required",
    ];
    !INFORMATIONAL.contains(&row.status.as_str())
        && !matches!(row.scope.as_str(), "agent" | "observability")
}

impl Row {
    fn backend_image(&self) -> bool {
        matches!(self.scope.as_str(), "backend" | "full")
    }

    fn in_progress(&self) -> bool {
        matches!(
            self.status.as_str(),
            "deployment-running"
                | "retry-runtime"
                | "approval-running"
                | "pending-approval"
                | "deployment-failed"
                | "approval-failed"
        )
    }
}

impl Journal {
    pub fn restart_allowed(&self) -> bool {
        match self.rows.as_slice() {
            [.., previous, last] if last.status == "reconciled" => {
                previous.status == "rolled-back" && previous.sha == last.sha
            }
            [.., last] => matches!(last.status.as_str(), "success" | "rolled-back"),
            [] => false,
        }
    }

    pub fn last_success(&self) -> Option<Success> {
        let row = self.rows.iter().rev().find(|row| {
            row.status == "success" && matches!(row.scope.as_str(), "frontend" | "backend" | "full")
        })?;
        Some(Success {
            time: row.time.clone(),
            sha: row.sha.clone(),
            scope: row.scope.clone(),
        })
    }

    fn deploy_chain(&self) -> Option<Vec<&Row>> {
        let last = self.rows.last()?;
        let frontend_unsettled =
            last.scope == "frontend" && !matches!(last.status.as_str(), "success" | "reconciled");
        if frontend_unsettled {
            return None;
        }
        Some(
            self.rows
                .iter()
                .filter(|row| row.scope != "frontend")
                .collect(),
        )
    }

    pub fn rollback(&self) -> Option<Rollback> {
        let chain = self.deploy_chain()?;
        let [earlier @ .., observing, success] = chain.as_slice() else {
            return None;
        };
        let settled = observing.status == "observing"
            && success.status == "success"
            && observing.sha == success.sha
            && observing.scope == success.scope
            && success.backend_image();
        if !settled {
            return None;
        }
        let target = previous_deploy(earlier, &success.sha)?;
        Some(Rollback {
            observed: success.sha.clone(),
            observed_at: success.time.clone(),
            observing_at: observing.time.clone(),
            target: target.sha.clone(),
            target_at: target.time.clone(),
        })
    }

    pub fn observing(&self) -> Option<Observing> {
        let chain = self.deploy_chain()?;
        let [earlier @ .., observing] = chain.as_slice() else {
            return None;
        };
        if observing.status != "observing" || !observing.backend_image() {
            return None;
        }
        let target = previous_deploy(earlier, &observing.sha)?;
        Some(Observing {
            sha: observing.sha.clone(),
            since: observing.time.clone(),
            target: target.sha.clone(),
            target_at: target.time.clone(),
        })
    }
}

fn previous_deploy<'a>(earlier: &[&'a Row], observed: &GitSha) -> Option<&'a Row> {
    let mut reverted: Vec<&GitSha> = Vec::new();
    for row in earlier.iter().rev() {
        if row.status == "rolled-back" {
            reverted.push(&row.sha);
            continue;
        }
        let skipped = row.status == "reconciled"
            || reverted.contains(&&row.sha)
            || (row.sha == *observed && row.in_progress());
        if skipped {
            continue;
        }
        let deployable = row.status == "success" && row.backend_image();
        return (deployable && row.sha != *observed).then_some(*row);
    }
    None
}
