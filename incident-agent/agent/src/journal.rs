use std::path::Path;

use incident::{Deploy, DeployScope};
use journal::Journal;

use crate::rfc3339;

fn scope_of(text: &str) -> Option<DeployScope> {
    match text {
        "frontend" => Some(DeployScope::Frontend),
        "backend" => Some(DeployScope::Backend),
        "full" => Some(DeployScope::Full),
        _ => None,
    }
}

pub(crate) struct DeployInfo {
    pub(crate) deploy: Deploy,
    pub(crate) observing_since: u64,
    pub(crate) settled: bool,
    pub(crate) target_ran_secs: Option<u64>,
}

pub(crate) fn last_deploy(path: &Path) -> Option<Deploy> {
    last_deploy_in(&journal::read(path).ok()?)
}

pub(crate) fn deploy_info(path: &Path) -> Option<DeployInfo> {
    let journal = journal::read(path).ok()?;
    if let Some(rollback) = journal.rollback() {
        let observing_since = rfc3339::parse_unix(&rollback.observing_at)?;
        let target_ran_secs = target_ran(observing_since, &rollback.target_at);
        return Some(DeployInfo {
            deploy: rollbackable_backend_image(rollback)?,
            observing_since,
            settled: true,
            target_ran_secs,
        });
    }
    if let Some(observing) = journal.observing() {
        let since = rfc3339::parse_unix(&observing.since)?;
        return Some(DeployInfo {
            deploy: Deploy {
                sha: observing.sha,
                previous_sha: observing.target,
                scope: DeployScope::Backend,
                at_unix: since,
            },
            observing_since: since,
            settled: false,
            target_ran_secs: target_ran(since, &observing.target_at),
        });
    }
    let deploy = last_deploy_in(&journal)?;
    Some(DeployInfo {
        observing_since: deploy.at_unix,
        deploy,
        settled: true,
        target_ran_secs: None,
    })
}

fn target_ran(observing_since: u64, target_at: &str) -> Option<u64> {
    observing_since.checked_sub(rfc3339::parse_unix(target_at)?)
}

fn last_deploy_in(journal: &Journal) -> Option<Deploy> {
    if let Some(rollback) = journal.rollback() {
        return rollbackable_backend_image(rollback);
    }
    let last = journal.last_success()?;
    let scope = match scope_of(&last.scope)? {
        DeployScope::Backend => DeployScope::Full,
        other => other,
    };
    Some(Deploy {
        sha: last.sha.clone(),
        previous_sha: last.sha,
        scope,
        at_unix: rfc3339::parse_unix(&last.time)?,
    })
}

fn rollbackable_backend_image(rollback: journal::Rollback) -> Option<Deploy> {
    Some(Deploy {
        sha: rollback.observed,
        previous_sha: rollback.target,
        scope: DeployScope::Backend,
        at_unix: rfc3339::parse_unix(&rollback.observed_at)?,
    })
}

#[cfg(test)]
mod tests;
