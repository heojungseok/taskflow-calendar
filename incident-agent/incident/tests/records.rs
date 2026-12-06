mod common;

use common::*;
use contract::{ActionResult, DiscordUserId, Outcome};
use incident::{Command, DeployScope, Event, Incidents, Notice, ProposedAction, Verdict};

fn verdict(incidents: &mut Incidents, incident: u64, by: &str, verdict: Verdict) -> Vec<Command> {
    incidents
        .handle(
            Event::VerdictGiven {
                incident,
                by: DiscordUserId::try_from(by.to_owned()).unwrap(),
                verdict,
            },
            T0 + 300,
        )
        .unwrap()
}

fn draft(commands: &[Command]) -> Option<String> {
    commands.iter().find_map(|c| match c {
        Command::SaveDraft { markdown, .. } => Some(markdown.clone()),
        _ => None,
    })
}

#[test]
fn verdict_with_the_actual_cause_goes_into_the_document_draft_and_marks_model_text() {
    let mut incidents = incidents();
    let incident = open_backend(&mut incidents, true, None);

    let markdown = draft(&verdict(
        &mut incidents,
        incident,
        OWNER,
        Verdict::Wrong {
            actual_cause: "Hikari 풀 크기 설정 누락".to_owned(),
        },
    ))
    .expect("draft");

    assert!(markdown.contains("Hikari 풀 크기 설정 누락"));
    assert!(
        markdown.contains("> "),
        "model text should be quoted: {markdown}"
    );
}

#[test]
fn verdict_from_someone_else_is_ignored() {
    let mut incidents = incidents();
    let incident = open_backend(&mut incidents, true, None);

    assert!(verdict(&mut incidents, incident, "999", Verdict::Correct).is_empty());
}

#[test]
fn execution_result_is_reported_once() {
    let mut incidents = incidents();
    let incident = open_backend(&mut incidents, true, None);
    let tick = incidents.handle(Event::Tick, T0 + 960).unwrap();
    let (_, _, issued) = proposals(&tick).remove(0);
    let commands = incidents
        .handle(
            approval(
                incident,
                ProposedAction::RestartBackend,
                OWNER,
                CODE,
                issued,
            ),
            issued + 10,
        )
        .unwrap();
    let request = written(&commands).remove(0);

    let first = finish(&mut incidents, &request, Outcome::Executed {}, issued + 20);
    let duplicate = finish(&mut incidents, &request, Outcome::Executed {}, issued + 21);

    assert!(first.iter().any(|c| matches!(
        c,
        Command::Post(Notice::ActionFinished {
            action: ProposedAction::RestartBackend,
            outcome: Outcome::Executed {},
            ..
        })
    )));
    assert!(duplicate.is_empty());
}

fn restart_request(incidents: &mut Incidents) -> contract::ActionRequest {
    let incident = open_backend(incidents, true, None);
    let tick = incidents.handle(Event::Tick, T0 + 960).unwrap();
    let (_, _, issued) = proposals(&tick).remove(0);
    let commands = incidents
        .handle(
            approval(
                incident,
                ProposedAction::RestartBackend,
                OWNER,
                CODE,
                issued,
            ),
            issued + 10,
        )
        .unwrap();
    written(&commands).remove(0)
}

fn rollback_request(incidents: &mut Incidents) -> (contract::ActionRequest, u64) {
    let incident = open_backend(incidents, true, deploy(DeployScope::Backend, T0 - 3_600));
    restart_executed(incidents, incident);
    incidents
        .handle(
            Event::AlertsResolved(vec![alert("backend", T0)]),
            T0 + 1_000,
        )
        .unwrap();
    let recur = receive(incidents, vec![alert("backend", T0 + 1_100)], T0 + 1_100);
    let (_, action, issued) = proposals(&recur).remove(0);
    let commands = incidents
        .handle(approval(incident, action, OWNER, CODE, issued), issued + 10)
        .unwrap();
    (written(&commands).remove(0), issued + 20)
}

fn notified_revert_pr(commands: &[Command]) -> Option<Option<contract::RevertPr>> {
    commands.iter().find_map(|c| match c {
        Command::Post(Notice::ActionFinished { revert_pr, .. }) => Some(revert_pr.clone()),
        _ => None,
    })
}

#[test]
fn the_revert_pr_of_a_rollback_reaches_the_result_notice() {
    let mut incidents = incidents();
    let (request, now) = rollback_request(&mut incidents);
    let reported = contract::RevertPr::NotCreated {};

    let commands = finish_with_revert_pr(&mut incidents, &request, reported.clone(), now);

    assert_eq!(notified_revert_pr(&commands), Some(Some(reported)));
}

#[test]
fn a_rollback_result_notice_names_the_rollback_and_its_target() {
    let mut incidents = incidents();
    let (request, now) = rollback_request(&mut incidents);
    let contract::Action::Rollback { target_sha } = request.action().clone() else {
        panic!("not a rollback request");
    };

    let commands = finish_with_revert_pr(
        &mut incidents,
        &request,
        contract::RevertPr::NotCreated {},
        now,
    );

    let action = commands.iter().find_map(|c| match c {
        Command::Post(Notice::ActionFinished { action, .. }) => Some(action.clone()),
        _ => None,
    });
    assert_eq!(action, Some(ProposedAction::Rollback { target_sha }));
}

#[test]
fn a_restart_result_never_carries_a_revert_pr_to_the_notice() {
    let mut incidents = incidents();
    let request = restart_request(&mut incidents);

    let commands = finish_with_revert_pr(
        &mut incidents,
        &request,
        contract::RevertPr::NotCreated {},
        T0 + 2_000,
    );

    assert_eq!(notified_revert_pr(&commands), Some(None));
}

#[test]
fn audit_log_keeps_who_did_what_without_totp_codes_and_survives_reopening() {
    let path = std::env::temp_dir().join(format!("incident-audit-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let mut incidents = Incidents::open(&path, settings()).unwrap();
        let incident = open_backend(&mut incidents, true, None);
        let tick = incidents.handle(Event::Tick, T0 + 960).unwrap();
        let (_, _, issued) = proposals(&tick).remove(0);
        incidents
            .handle(
                approval(
                    incident,
                    ProposedAction::RestartBackend,
                    "999",
                    "314159",
                    issued,
                ),
                issued + 5,
            )
            .unwrap();
        incidents
            .handle(
                approval(
                    incident,
                    ProposedAction::RestartBackend,
                    OWNER,
                    CODE,
                    issued,
                ),
                issued + 10,
            )
            .unwrap();
    }
    let reopened_tick = {
        let mut incidents = Incidents::open(&path, settings()).unwrap();
        incidents.handle(Event::Tick, T0 + 1_020).unwrap()
    };

    let bytes = std::fs::read(&path).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let _ = std::fs::remove_file(&path);
    assert!(text.contains("999"), "foreign presser should be recorded");
    assert!(
        !text.contains("314159") && !text.contains(CODE),
        "TOTP codes must not be stored"
    );
    assert!(
        proposals(&reopened_tick).is_empty(),
        "state must survive reopening"
    );
}

#[test]
fn a_liveness_result_without_a_request_becomes_an_auto_restart_notice() {
    let mut incidents = incidents();
    for outcome in [
        Outcome::Executed {},
        Outcome::Failed {
            reason: "docker".to_owned(),
        },
        Outcome::Rejected {
            reason: "stopped".to_owned(),
        },
    ] {
        let result = ActionResult::new(
            contract::RequestId::try_from("liveness-1764120000".to_owned()).unwrap(),
            outcome.clone(),
            T0,
        )
        .with_trigger(contract::Trigger::Liveness);

        let commands = incidents
            .handle(Event::ExecutionResult(result), T0)
            .unwrap();

        assert!(
            matches!(
                commands.as_slice(),
                [Command::Post(Notice::AutoRestart { outcome: posted })] if posted == &outcome
            ),
            "{outcome:?}"
        );
    }
}

#[test]
fn a_result_without_trigger_and_request_is_still_ignored() {
    let mut incidents = incidents();
    let result = ActionResult::new(
        contract::RequestId::try_from("liveness-1".to_owned()).unwrap(),
        Outcome::Executed {},
        T0,
    );

    let commands = incidents
        .handle(Event::ExecutionResult(result), T0)
        .unwrap();

    assert!(commands.is_empty());
}

#[test]
fn draft_names_the_known_incident_and_its_evidence_source_without_the_action_text() {
    let mut incidents = incidents();
    let commands = receive(&mut incidents, vec![alert("backend", T0)], T0);
    let posted = analyze_all_with(&mut incidents, &commands, true, None, T0 + 60, |report| {
        report.known_incident = Some(analyzer::KnownMatch {
            source: "a-doc.md".to_owned(),
            visitor_triggerable: false,
            origin: analyzer::KnowledgeOrigin::Repro,
            action: "문서에 적힌 조치 본문".to_owned(),
        });
    });
    let incident = incident_ids(&posted)[0];

    let markdown = draft(&verdict(
        &mut incidents,
        incident,
        OWNER,
        Verdict::Wrong {
            actual_cause: "실제 원인".to_owned(),
        },
    ))
    .expect("draft");

    assert!(
        markdown.contains("- 알려진 장애: a-doc.md (문서 근거 출처: 재현)"),
        "{markdown}"
    );
    assert!(!markdown.contains("문서에 적힌 조치 본문"), "{markdown}");
}
