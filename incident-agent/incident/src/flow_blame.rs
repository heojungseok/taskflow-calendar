use analyzer::{Blame, Condition, Nature};
use rusqlite::Connection;

use crate::error::Res;
use crate::{Command, Deploy, DeployScope, Notice, ProposedAction, Settings};
use crate::{blame_store, incident_store, proposal_store};

struct Judgement {
    incident: u64,
    certain: bool,
    unmet: Vec<Condition>,
    nature: Nature,
}

pub(crate) fn judge(
    conn: &Connection,
    settings: &Settings,
    incident: u64,
    blame: &Blame,
    nature: Nature,
    deploy: Option<&Deploy>,
    now: u64,
) -> Res<Vec<Command>> {
    let (certain, unmet) = match blame {
        Blame::NotDeploy => return Ok(Vec::new()),
        Blame::Pending { unmet, deploy_sha } => {
            let rest = without_proximity(unmet);
            let state = if rest.is_empty() {
                "pending_certain"
            } else {
                "pending_ambiguous"
            };
            blame_store::save(
                conn,
                incident,
                state,
                &blame_store::keys(unmet),
                Some(deploy_sha),
            )?;
            return Ok(Vec::new());
        }
        Blame::Certain => (true, Vec::new()),
        Blame::Ambiguous { unmet } => (false, unmet.clone()),
    };
    let judgement = Judgement {
        incident,
        certain,
        unmet,
        nature,
    };
    decide(conn, settings, &judgement, deploy, now)
}

fn without_proximity(unmet: &[Condition]) -> Vec<Condition> {
    unmet
        .iter()
        .copied()
        .filter(|c| *c != Condition::Proximity)
        .collect()
}

pub(crate) fn settled(
    conn: &Connection,
    settings: &Settings,
    deploy: &Deploy,
    now: u64,
) -> Res<Vec<Command>> {
    if !rollbackable(deploy, settings, now) {
        return Ok(Vec::new());
    }
    let mut commands = Vec::new();
    for pending in blame_store::pending_unsettled(conn, deploy.sha.as_str())? {
        incident_store::set_deploy(conn, pending.incident, deploy)?;
        let certain = pending.certain_after_settling
            && !blame_store::rolled_back_recently(conn, deploy.previous_sha.as_str(), now)?;
        let blame = if certain {
            Blame::Certain
        } else {
            Blame::Ambiguous {
                unmet: pending.unmet.clone(),
            }
        };
        commands.push(Command::Post(Notice::Rejudged {
            incident: pending.incident,
            blame,
        }));
        let judgement = Judgement {
            incident: pending.incident,
            certain,
            unmet: pending.unmet,
            nature: incident_store::nature(conn, pending.incident)?,
        };
        commands.extend(decide(conn, settings, &judgement, Some(deploy), now)?);
    }
    Ok(commands)
}

fn decide(
    conn: &Connection,
    settings: &Settings,
    judgement: &Judgement,
    deploy: Option<&Deploy>,
    now: u64,
) -> Res<Vec<Command>> {
    let Some(deploy) = deploy.filter(|d| rollbackable(d, settings, now)) else {
        return Ok(Vec::new());
    };
    let incident = judgement.incident;
    let target = deploy.previous_sha.clone();
    let certain =
        judgement.certain && !blame_store::rolled_back_recently(conn, target.as_str(), now)?;
    let state = if certain { "certain" } else { "ambiguous" };
    let unmet = blame_store::keys(&judgement.unmet);
    blame_store::save(conn, incident, state, &unmet, Some(deploy.sha.as_str()))?;
    let rollback = ProposedAction::Rollback {
        target_sha: target.clone(),
    };
    let ttl = settings.button_ttl_secs;
    if certain {
        proposal_store::insert(conn, incident, &rollback, now, ttl, 0)?;
        return Ok(vec![Command::Post(Notice::Proposal {
            incident,
            action: rollback,
            issued_at_unix: now,
        })]);
    }
    if judgement.nature == Nature::Periodic {
        return Ok(Vec::new());
    }
    proposal_store::insert(conn, incident, &rollback, now, ttl, 0)?;
    proposal_store::insert(conn, incident, &ProposedAction::RestartBackend, now, ttl, 0)?;
    Ok(vec![Command::Post(Notice::Choice {
        incident,
        target_sha: target,
        issued_at_unix: now,
    })])
}

fn rollbackable(deploy: &Deploy, settings: &Settings, now: u64) -> bool {
    deploy.scope == DeployScope::Backend
        && now.saturating_sub(deploy.at_unix) <= settings.rollback_window_secs
}
