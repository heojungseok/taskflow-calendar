use std::path::Path;

use contract::GitSha;
use journal::ReadError;

fn read(path: &Path) -> Result<journal::Journal, String> {
    journal::read(path).map_err(|error| match error {
        ReadError::Unreadable => "deploy journal unreadable".to_owned(),
        ReadError::Malformed => "deploy journal malformed".to_owned(),
    })
}

pub(crate) fn restart_allowed(path: &Path) -> Result<(), String> {
    if read(path)?.restart_allowed() {
        return Ok(());
    }
    Err("deploy in progress or unsettled".to_owned())
}

pub(crate) fn rollback_pair(path: &Path, target: &GitSha) -> Result<(GitSha, GitSha), String> {
    match read(path)?.rollback() {
        Some(rollback) if &rollback.target == target => Ok((rollback.observed, rollback.target)),
        _ => Err("rollback not allowed".to_owned()),
    }
}
