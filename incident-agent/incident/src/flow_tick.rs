use std::collections::BTreeMap;

use analyzer::Nature;
use rusqlite::Connection;

use crate::error::Res;
use crate::flow_alerts::{recurrence, restart_wait_end};
use crate::proposal_store::Expired;
use crate::{ButtonState, Command, Notice, ProposedAction, Settings};
use crate::{blame_store, incident_store, proposal_store};

const UNSETTLED_AFTER_RESTART_SECS: u64 = 900;
const PENDING_LIMIT_SECS: u64 = 1_800;

pub(crate) fn tick(conn: &Connection, settings: &Settings, now: u64) -> Res<Vec<Command>> {
    let mut commands = expire(conn, settings, now)?;
    commands.extend(propose_restarts(conn, settings, now)?);
    commands.extend(propose_rollbacks(conn, settings, now)?);
    Ok(commands)
}

fn propose_rollbacks(conn: &Connection, settings: &Settings, now: u64) -> Res<Vec<Command>> {
    let mut commands = Vec::new();
    let restarted_by = now.saturating_sub(UNSETTLED_AFTER_RESTART_SECS);
    let restarted_since = now.saturating_sub(settings.recurrence_window_secs);
    let window = (restarted_since, restarted_by);
    for incident in incident_store::unsettled_after_restart(conn, window)? {
        commands.extend(recurrence(conn, settings, incident, now)?);
    }
    Ok(commands)
}

fn expire(conn: &Connection, settings: &Settings, now: u64) -> Res<Vec<Command>> {
    let mut groups: BTreeMap<(u64, u64), Vec<Expired>> = BTreeMap::new();
    for row in proposal_store::expired_open(conn, now)? {
        proposal_store::close(conn, row.id, "expired")?;
        groups
            .entry((row.incident, row.issued_at))
            .or_default()
            .push(row);
    }
    let mut commands = Vec::new();
    for ((incident, issued_at_unix), group) in &groups {
        commands.push(Command::Post(Notice::ProposalState {
            incident: *incident,
            issued_at_unix: *issued_at_unix,
            state: ButtonState::Expired,
        }));
        if group[0].reoffers > 0 {
            commands.push(Command::Post(Notice::ManualOnly {
                incident: *incident,
                reason: "승인 버튼이 두 번 만료돼 사람이 직접 처리해야 한다".to_owned(),
            }));
            continue;
        }
        commands.push(reoffer(conn, settings, group, now)?);
    }
    Ok(commands)
}

fn reoffer(conn: &Connection, settings: &Settings, group: &[Expired], now: u64) -> Res<Command> {
    let incident = group[0].incident;
    for row in group {
        let ttl = settings.button_ttl_secs;
        proposal_store::insert(conn, incident, &row.action, now, ttl, 1)?;
    }
    let target = group.iter().find_map(|row| match &row.action {
        ProposedAction::Rollback { target_sha } => Some(target_sha.clone()),
        ProposedAction::RestartBackend => None,
    });
    Ok(Command::Post(match target {
        Some(target_sha) if group.len() > 1 => Notice::Choice {
            incident,
            target_sha,
            issued_at_unix: now,
        },
        _ => Notice::Proposal {
            incident,
            action: group[0].action.clone(),
            issued_at_unix: now,
        },
    }))
}

fn propose_restarts(conn: &Connection, settings: &Settings, now: u64) -> Res<Vec<Command>> {
    let mut commands = Vec::new();
    for candidate in incident_store::restart_candidates(conn)? {
        let pending_expired = now >= candidate.first_seen_at.saturating_add(PENDING_LIMIT_SECS);
        if blame_store::holds_restart(conn, candidate.id, pending_expired)? {
            continue;
        }
        let wait = match candidate.nature {
            Nature::Periodic => continue,
            Nature::Burst => settings.burst_restart_after_secs,
            Nature::Unknown => settings.restart_after_secs,
        };
        let due = restart_wait_end(candidate.first_seen_at, candidate.earliest_start, wait)?;
        if now < due
            || proposal_store::restart_proposed(conn, candidate.id)?
            || proposal_store::outstanding_restart(conn, now)?
        {
            continue;
        }
        let action = ProposedAction::RestartBackend;
        proposal_store::insert(
            conn,
            candidate.id,
            &action,
            now,
            settings.button_ttl_secs,
            0,
        )?;
        commands.push(Command::Post(Notice::Proposal {
            incident: candidate.id,
            action,
            issued_at_unix: now,
        }));
    }
    Ok(commands)
}
