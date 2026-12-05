use contract::{ActionResult, DiscordUserId, Outcome, Trigger};
use rusqlite::Connection;

use crate::audit::{outcome_text, record};
use crate::error::Res;
use crate::proposal::Proposal;
use crate::{Approval, ButtonState, Command, Notice, ProposedAction, Settings, Verdict};
use crate::{draft, incident_store, proposal_store};

pub(crate) fn approval_requested(
    conn: &Connection,
    settings: &Settings,
    approval: &Approval,
    now: u64,
) -> Res<Vec<Command>> {
    let Some(pending) = Proposal::find_open(conn, approval)? else {
        record(
            conn,
            now,
            "approval_ignored",
            "no open proposal for this incident, action and button time",
        )?;
        return Ok(vec![Command::Post(Notice::NoOpenProposal {
            incident: approval.incident,
        })]);
    };
    let approved = match pending.approve(approval, &settings.owner, now) {
        Ok(approved) => approved,
        Err(rejection) => {
            record(conn, now, "approval_ignored", rejection.reason())?;
            return Ok(Vec::new());
        }
    };
    let (id, attempt) = (approved.id(), approved.attempt());
    let request = approved.into_request(now)?;
    proposal_store::mark_pending(
        conn,
        id,
        attempt,
        request.request_id().as_str(),
        request.expires_at_unix(),
    )?;
    proposal_store::supersede_siblings(
        conn,
        approval.incident,
        approval.button_issued_at_unix,
        id,
    )?;
    let processing = state_notice(
        approval.incident,
        approval.button_issued_at_unix,
        ButtonState::Processing,
    );
    Ok(vec![Command::WriteRequest(request), processing])
}

fn state_notice(incident: u64, issued_at_unix: u64, state: ButtonState) -> Command {
    Command::Post(Notice::ProposalState {
        incident,
        issued_at_unix,
        state,
    })
}

pub(crate) fn execution_result(
    conn: &Connection,
    result: &ActionResult,
    now: u64,
) -> Res<Vec<Command>> {
    if result.trigger() == Some(Trigger::Liveness) {
        let text = outcome_text(result.outcome());
        record(conn, now, "auto_restart", &text)?;
        if matches!(result.outcome(), Outcome::Executed {}) {
            let closed = proposal_store::close_open_restarts(conn, &text)?;
            for incident in closed {
                incident_store::mark_action_executed(conn, incident, result.finished_at_unix())?;
            }
        }
        return Ok(vec![Command::Post(Notice::AutoRestart {
            outcome: result.outcome().clone(),
        })]);
    }
    let request_id = result.request_id().as_str();
    let Some(request) = proposal_store::request(conn, request_id)? else {
        record(conn, now, "result_ignored", "unknown request id")?;
        return Ok(Vec::new());
    };
    if request.answered {
        record(conn, now, "result_ignored", "duplicate result")?;
        return Ok(Vec::new());
    }
    let text = outcome_text(result.outcome());
    proposal_store::answer_request(conn, request_id, &text)?;
    let finished = Command::Post(Notice::ActionFinished {
        incident: request.incident,
        action: request.action.clone(),
        outcome: result.outcome().clone(),
        revert_pr: match request.action {
            ProposedAction::Rollback { .. } => result.revert_pr().cloned(),
            ProposedAction::RestartBackend => None,
        },
    });
    let button = match result.outcome() {
        Outcome::Rejected { .. } => ButtonState::Reopened,
        done => ButtonState::Done {
            outcome: done.clone(),
        },
    };
    let state = state_notice(request.incident, request.issued_at, button);
    match result.outcome() {
        Outcome::Executed {} => {
            proposal_store::close(conn, request.proposal, &text)?;
            incident_store::mark_action_executed(
                conn,
                request.incident,
                result.finished_at_unix(),
            )?;
            let mut commands = vec![finished, state];
            commands.extend(supersede_others(
                conn,
                request.incident,
                result.finished_at_unix(),
            )?);
            Ok(commands)
        }
        Outcome::Rejected { .. } => {
            proposal_store::reopen(conn, request.proposal, &text)?;
            proposal_store::reopen_siblings(conn, request.incident, request.issued_at)?;
            Ok(vec![finished, state])
        }
        Outcome::Failed { .. } => {
            proposal_store::close(conn, request.proposal, &text)?;
            let manual = Command::Post(Notice::ManualOnly {
                incident: request.incident,
                reason: "실행이 실패해 사람이 직접 처리해야 한다".to_owned(),
            });
            Ok(vec![finished, state, manual])
        }
    }
}

fn supersede_others(conn: &Connection, by: u64, finished_at: u64) -> Res<Vec<Command>> {
    for other in incident_store::ongoing_except(conn, by)? {
        incident_store::mark_action_executed(conn, other, finished_at)?;
    }
    let reason = format!("superseded by incident {by}");
    let closed = proposal_store::close_open_elsewhere(conn, by, &reason)?;
    Ok(closed
        .into_iter()
        .map(|(other, issued_at)| state_notice(other, issued_at, ButtonState::Superseded { by }))
        .collect())
}

pub(crate) fn verdict_given(
    conn: &Connection,
    settings: &Settings,
    incident: u64,
    by: &DiscordUserId,
    verdict: &Verdict,
    now: u64,
) -> Res<Vec<Command>> {
    if by != &settings.owner {
        record(conn, now, "verdict_ignored", "presser is not the owner")?;
        return Ok(Vec::new());
    }
    let Some(data) = incident_store::draft_data(conn, incident)? else {
        record(conn, now, "verdict_ignored", "unknown incident")?;
        return Ok(Vec::new());
    };
    let actual = match verdict {
        Verdict::Wrong { actual_cause } => Some(actual_cause.as_str()),
        Verdict::Correct => None,
    };
    incident_store::set_verdict(conn, incident, draft::verdict_text(verdict), actual)?;
    Ok(vec![Command::SaveDraft {
        incident,
        markdown: draft::markdown(incident, &data, verdict),
    }])
}
