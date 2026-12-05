mod common;

use analyzer::{Blame, Condition, Nature};
use common::*;
use contract::{GitSha, Outcome};
use incident::{ButtonState, Command, DeployScope, Event, Incidents, Notice, ProposedAction};

fn rollback() -> ProposedAction {
    ProposedAction::Rollback {
        target_sha: GitSha::try_from(PREVIOUS.to_owned()).unwrap(),
    }
}

fn open_choice(incidents: &mut Incidents) -> u64 {
    let commands = receive(incidents, vec![alert("backend", T0)], T0);
    let mut out = Vec::new();
    for command in &commands {
        if let Command::Analyze { batch, alerts } = command {
            let mut reports = reports(alerts, true);
            for report in &mut reports {
                report.blame = Blame::Ambiguous {
                    unmet: vec![Condition::ChangedSource],
                };
                report.nature = Nature::Burst;
            }
            out.extend(
                incidents
                    .handle(
                        Event::Analyzed {
                            batch: *batch,
                            reports,
                            last_deploy: deploy(DeployScope::Backend, T0 - 600),
                        },
                        T0 + 60,
                    )
                    .unwrap(),
            );
        }
    }
    incident_ids(&out)[0]
}

fn states(commands: &[Command]) -> Vec<(u64, u64, ButtonState)> {
    commands
        .iter()
        .filter_map(|c| match c {
            Command::Post(Notice::ProposalState {
                incident,
                issued_at_unix,
                state,
            }) => Some((*incident, *issued_at_unix, state.clone())),
            _ => None,
        })
        .collect()
}

fn approve(incidents: &mut Incidents, id: u64, action: ProposedAction) -> Vec<Command> {
    incidents
        .handle(approval(id, action, OWNER, CODE, T0 + 60), T0 + 120)
        .unwrap()
}

#[test]
fn h1_h5_코드를_내면_그_메시지의_버튼이_모두_처리_중으로_바뀐다() {
    let mut incidents = incidents();
    let id = open_choice(&mut incidents);

    let approved = approve(&mut incidents, id, rollback());

    assert_eq!(
        states(&approved),
        vec![(id, T0 + 60, ButtonState::Processing)]
    );
}

#[test]
fn h2_실행_결과가_오면_결과로_바뀐다() {
    let mut incidents = incidents();
    let id = open_choice(&mut incidents);
    let approved = approve(&mut incidents, id, rollback());

    let done = finish(
        &mut incidents,
        &written(&approved)[0],
        Outcome::Executed {},
        T0 + 300,
    );

    assert_eq!(
        states(&done),
        vec![(
            id,
            T0 + 60,
            ButtonState::Done {
                outcome: Outcome::Executed {}
            }
        )]
    );
}

#[test]
fn h3_실행기가_거부하면_버튼을_다시_살린다() {
    let mut incidents = incidents();
    let id = open_choice(&mut incidents);
    let approved = approve(&mut incidents, id, ProposedAction::RestartBackend);
    let rejected = Outcome::Rejected {
        reason: "totp mismatch".to_owned(),
    };

    let done = finish(&mut incidents, &written(&approved)[0], rejected, T0 + 300);

    assert_eq!(states(&done), vec![(id, T0 + 60, ButtonState::Reopened)]);
}

#[test]
fn h4_버튼이_만료되면_그_메시지를_만료로_바꾸고_새로_제안한다() {
    let mut incidents = incidents();
    let id = open_choice(&mut incidents);

    let tick = incidents.handle(Event::Tick, T0 + 700).unwrap();

    assert_eq!(states(&tick), vec![(id, T0 + 60, ButtonState::Expired)]);
    assert!(tick.iter().any(|c| matches!(
        c,
        Command::Post(Notice::Choice { issued_at_unix, .. }) if *issued_at_unix == T0 + 700
    )));
}
