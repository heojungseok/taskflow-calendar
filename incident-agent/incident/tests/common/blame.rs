use analyzer::{Blame, Condition, Nature};
use contract::GitSha;
use incident::{Command, Deploy, DeployScope, Event, Incidents, Notice, ProposedAction};

use super::*;

pub fn rollback() -> ProposedAction {
    ProposedAction::Rollback {
        target_sha: GitSha::try_from(PREVIOUS.to_owned()).unwrap(),
    }
}

pub fn judged(
    incidents: &mut Incidents,
    blame: Blame,
    nature: Nature,
    last_deploy: Option<Deploy>,
    at: u64,
) -> Vec<Command> {
    judged_alert(
        incidents,
        alert("backend", at),
        blame,
        nature,
        last_deploy,
        at,
    )
}

pub fn judged_alert(
    incidents: &mut Incidents,
    fired: Alert,
    blame: Blame,
    nature: Nature,
    last_deploy: Option<Deploy>,
    at: u64,
) -> Vec<Command> {
    let commands = receive(incidents, vec![fired], at);
    let mut out = Vec::new();
    for command in &commands {
        if let Command::Analyze { batch, alerts } = command {
            let mut reports = reports(alerts, true);
            for report in &mut reports {
                report.blame = blame.clone();
                report.nature = nature;
            }
            out.extend(
                incidents
                    .handle(
                        Event::Analyzed {
                            batch: *batch,
                            reports,
                            last_deploy: last_deploy.clone(),
                        },
                        at + 60,
                    )
                    .unwrap(),
            );
        }
    }
    out
}

pub fn backend_deploy() -> Option<Deploy> {
    deploy(DeployScope::Backend, T0 - 600)
}

pub fn ambiguous() -> Blame {
    Blame::Ambiguous {
        unmet: vec![Condition::ChangedSource],
    }
}

pub fn choices(commands: &[Command]) -> Vec<(u64, ProposedAction, u64)> {
    commands
        .iter()
        .filter_map(|c| match c {
            Command::Post(Notice::Choice {
                incident,
                target_sha,
                issued_at_unix,
            }) => Some((
                *incident,
                ProposedAction::Rollback {
                    target_sha: target_sha.clone(),
                },
                *issued_at_unix,
            )),
            _ => None,
        })
        .collect()
}

pub fn approve(
    incidents: &mut Incidents,
    incident: u64,
    action: ProposedAction,
    issued: u64,
    now: u64,
) -> Vec<Command> {
    incidents
        .handle(approval(incident, action, OWNER, CODE, issued), now)
        .unwrap()
}
