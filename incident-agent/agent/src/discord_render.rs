use analyzer::{Analysis, Report, Suspect};
use contract::{GitSha, Outcome, RevertPr};
use incident::{Notice, ProposedAction};

use crate::custom_id::CustomId;
use crate::discord_text::{
    analysis_text, blame_text, degraded_text, known_incident_text, log_links, missing_text,
    nature_text, safe, suspect_text, trail_text,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Button {
    pub(crate) label: String,
    pub(crate) custom_id: CustomId,
    pub(crate) danger: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Message {
    pub(crate) text: String,
    pub(crate) buttons: Vec<Button>,
}

const MAX_TEXT_CHARS: usize = 1900;
const MAX_SUSPECTS: usize = 3;
fn truncated(text: String) -> String {
    if text.chars().count() <= MAX_TEXT_CHARS {
        return text;
    }
    text.chars().take(MAX_TEXT_CHARS).collect::<String>() + "…"
}

fn plain(text: String) -> Message {
    Message {
        text: truncated(text),
        buttons: Vec::new(),
    }
}

fn first_trace_id(report: &Report) -> Option<&str> {
    report.suspects.iter().find_map(|suspect| match suspect {
        Suspect::NewError { first: group, .. } | Suspect::IncreasedError { group, .. } => {
            group.trace_ids.first().map(String::as_str)
        }
        _ => None,
    })
}

fn render_incident(incident: u64, report: &Report, grafana_url: Option<&str>) -> Message {
    let names: Vec<String> = report
        .alerts
        .iter()
        .map(|alert| safe(&alert.name))
        .collect();
    let mut lines = vec![
        format!("**장애 #{incident}** {}", names.join(", ")),
        analysis_text(&report.analysis),
        nature_text(report.nature).to_owned(),
        trail_text(&report.trail),
    ];
    if report.degraded {
        lines.push(degraded_text().to_owned());
    }
    lines.extend(blame_text(&report.blame, report.deploy_summary.as_deref()));
    lines.extend(missing_text(&report.missing));
    if let Some(base) = grafana_url {
        lines.push(log_links(
            base,
            &report.trail.window,
            first_trace_id(report),
        ));
    }
    if let Some(known) = &report.known_incident {
        lines.push(known_incident_text(known));
    }
    if !report.suspects.is_empty() {
        lines.push("코드가 고른 의심".to_owned());
        lines.extend(report.suspects.iter().take(MAX_SUSPECTS).map(suspect_text));
    }
    let text = lines.join("\n");
    let buttons = if matches!(report.analysis, Analysis::Guess(_)) {
        vec![
            Button {
                label: "맞음".to_owned(),
                custom_id: CustomId::Correct { incident },
                danger: false,
            },
            Button {
                label: "틀림".to_owned(),
                custom_id: CustomId::Wrong { incident },
                danger: false,
            },
        ]
    } else {
        Vec::new()
    };
    Message {
        text: truncated(text),
        buttons,
    }
}

fn render_proposal(incident: u64, action: &ProposedAction, issued_at_unix: u64) -> Message {
    let summary = action_summary(action);
    let label = match action {
        ProposedAction::RestartBackend => "재시작 승인",
        ProposedAction::Rollback { .. } => "되돌리기 승인",
    };
    Message {
        text: format!("**조치 제안 #{incident}** {summary}"),
        buttons: vec![Button {
            label: label.to_owned(),
            custom_id: CustomId::Act {
                incident,
                action: action.clone(),
                issued_at_unix,
            },
            danger: true,
        }],
    }
}

fn render_choice(incident: u64, target_sha: &GitSha, issued_at_unix: u64) -> Message {
    let rollback = ProposedAction::Rollback {
        target_sha: target_sha.clone(),
    };
    let mut message = render_proposal(incident, &rollback, issued_at_unix);
    let restart = render_proposal(incident, &ProposedAction::RestartBackend, issued_at_unix);
    message.buttons.extend(restart.buttons);
    message
}

fn action_summary(action: &ProposedAction) -> String {
    match action {
        ProposedAction::RestartBackend => "backend 재시작".to_owned(),
        ProposedAction::Rollback { target_sha } => {
            format!("{} 로 되돌리기", &target_sha.as_str()[..7])
        }
    }
}

pub(crate) fn outcome_text(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Executed {} => "조치를 실행했다".to_owned(),
        Outcome::Rejected { reason } => format!("조치가 거절됐다: {}", safe(reason)),
        Outcome::Failed { reason } => format!("조치가 실패했다: {}", safe(reason)),
    }
}

fn auto_restart_text(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Executed {} => "backend를 다시 시작했다".to_owned(),
        Outcome::Failed { reason } => format!("재시작이 실패했다: {}", safe(reason)),
        Outcome::Rejected { reason } => format!(
            "자동 재시작을 멈췄다. 사람이 확인해야 한다: {}",
            safe(reason)
        ),
    }
}

fn revert_pr_text(revert_pr: Option<&RevertPr>) -> String {
    match revert_pr {
        Some(RevertPr::Created { url }) => {
            format!(
                "\n되돌리기 PR을 만들었다. 원인을 확인해 머지하거나 닫아라: {}",
                url.as_str()
            )
        }
        Some(RevertPr::NotCreated {}) => {
            "\n되돌리기 PR을 만들지 못했다. main에서 직접 되돌려야 한다".to_owned()
        }
        None => String::new(),
    }
}

pub(crate) fn render(notice: &Notice, grafana_url: Option<&str>) -> Message {
    match notice {
        Notice::Incident { incident, report } => render_incident(*incident, report, grafana_url),
        Notice::Proposal {
            incident,
            action,
            issued_at_unix,
        } => render_proposal(*incident, action, *issued_at_unix),
        Notice::Choice {
            incident,
            target_sha,
            issued_at_unix,
        } => render_choice(*incident, target_sha, *issued_at_unix),
        Notice::ProposalState { .. } => plain(String::new()),
        Notice::Rejudged { incident, blame } => {
            let mut lines = vec![format!("**장애 #{incident} 다시 판정**")];
            lines.extend(blame_text(blame, None));
            plain(lines.join("\n"))
        }
        Notice::ManualOnly { incident, reason } => {
            plain(format!("**수동 조치 필요 #{incident}** {}", safe(reason)))
        }
        Notice::NoOpenProposal { incident } => plain(format!(
            "**승인을 처리하지 않았다 #{incident}** 열린 제안이 없다. 만료됐거나 이미 처리됐다"
        )),
        Notice::LimitExceeded(alerts) => plain(format!(
            "알림 {}건이 하루 분석 한도를 넘어 분석하지 않았다",
            alerts.len()
        )),
        Notice::ActionFinished {
            incident,
            action,
            outcome,
            revert_pr,
        } => plain(format!(
            "**조치 결과 #{incident}** {} — {}{}",
            action_summary(action),
            outcome_text(outcome),
            revert_pr_text(revert_pr.as_ref())
        )),
        Notice::AlertJoined { incident, alert } => plain(format!(
            "**장애 #{incident}에 알림 추가** {}/{}. 같은 장애로 보고 새로 분석하지 않았다",
            safe(&alert.name),
            safe(alert.service.as_str())
        )),
        Notice::AutoRestart { outcome } => plain(format!(
            "**liveness 실패로 자동 재시작** {}",
            auto_restart_text(outcome)
        )),
    }
}

#[cfg(test)]
mod blame_tests;
#[cfg(test)]
mod known_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trail_tests;
