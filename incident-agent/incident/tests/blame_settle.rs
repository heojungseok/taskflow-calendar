mod common;

use analyzer::{Blame, Condition, Nature};
use common::blame::*;
use common::*;
use contract::Outcome;
use incident::{Command, Event, Notice, ProposedAction};

#[test]
fn p2_관찰_중_사건은_보류했다가_배포가_자리잡으면_다시_판정한다() {
    let mut incidents = incidents();
    let pending = Blame::Pending {
        unmet: Vec::new(),
        deploy_sha: CURRENT.to_owned(),
    };

    let posted = judged(&mut incidents, pending, Nature::Burst, None, T0);
    let tick = incidents.handle(Event::Tick, T0 + 960).unwrap();
    let settled = incidents
        .handle(Event::DeploySettled(backend_deploy().unwrap()), T0 + 970)
        .unwrap();

    let id = incident_ids(&posted)[0];
    assert!(proposals(&posted).is_empty());
    assert!(proposals(&tick).is_empty());
    assert_eq!(proposals(&settled), vec![(id, rollback(), T0 + 970)]);
}

#[test]
fn p2_보류_중_못_넘은_조건이_있으면_자리잡은_뒤_두_버튼이다() {
    let mut incidents = incidents();
    let pending = Blame::Pending {
        unmet: vec![Condition::ChangedSource],
        deploy_sha: CURRENT.to_owned(),
    };
    let posted = judged(&mut incidents, pending, Nature::Burst, None, T0);

    let settled = incidents
        .handle(Event::DeploySettled(backend_deploy().unwrap()), T0 + 970)
        .unwrap();
    let again = incidents
        .handle(Event::DeploySettled(backend_deploy().unwrap()), T0 + 980)
        .unwrap();

    assert_eq!(
        choices(&settled),
        vec![(incident_ids(&posted)[0], rollback(), T0 + 970)]
    );
    assert!(choices(&again).is_empty());
}

#[test]
fn p3_자리잡았다는_소식이_30분_넘게_없으면_보류를_풀고_재시작_경로로_간다() {
    let mut incidents = incidents();
    let pending = Blame::Pending {
        unmet: Vec::new(),
        deploy_sha: CURRENT.to_owned(),
    };
    judged(&mut incidents, pending, Nature::Burst, None, T0);

    let waiting = incidents.handle(Event::Tick, T0 + 1_000).unwrap();
    let given_up = incidents.handle(Event::Tick, T0 + 60 + 1_800).unwrap();

    assert!(proposals(&waiting).is_empty());
    assert_eq!(
        proposals(&given_up)
            .into_iter()
            .map(|p| p.1)
            .collect::<Vec<_>>(),
        vec![ProposedAction::RestartBackend]
    );
}

fn pending_on(sha: &str) -> Blame {
    Blame::Pending {
        unmet: Vec::new(),
        deploy_sha: sha.to_owned(),
    }
}

fn rejudged(commands: &[Command]) -> Vec<(u64, Blame)> {
    commands
        .iter()
        .filter_map(|c| match c {
            Command::Post(Notice::Rejudged { incident, blame }) => Some((*incident, blame.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn r1_보류한_배포와_다른_배포가_자리잡으면_다시_판정하지_않는다() {
    let mut incidents = incidents();
    judged(
        &mut incidents,
        pending_on(PREVIOUS),
        Nature::Burst,
        None,
        T0,
    );

    let settled = incidents
        .handle(Event::DeploySettled(backend_deploy().unwrap()), T0 + 970)
        .unwrap();

    assert!(proposals(&settled).is_empty());
    assert!(choices(&settled).is_empty());
}

#[test]
fn r1_보류를_풀고_재시작으로_넘어간_사건은_나중에_자리잡아도_다시_판정하지_않는다() {
    let mut incidents = incidents();
    judged(&mut incidents, pending_on(CURRENT), Nature::Burst, None, T0);
    incidents.handle(Event::Tick, T0 + 60 + 1_800).unwrap();

    let settled = incidents
        .handle(Event::DeploySettled(backend_deploy().unwrap()), T0 + 1_900)
        .unwrap();

    assert!(proposals(&settled).is_empty());
    assert!(choices(&settled).is_empty());
}

#[test]
fn r7_다시_판정하면_판정과_못_넘은_조건을_알린다() {
    let mut incidents = incidents();
    let pending = Blame::Pending {
        unmet: vec![Condition::ChangedSource, Condition::Proximity],
        deploy_sha: CURRENT.to_owned(),
    };
    let posted = judged(&mut incidents, pending, Nature::Periodic, None, T0);

    let settled = incidents
        .handle(Event::DeploySettled(backend_deploy().unwrap()), T0 + 970)
        .unwrap();

    assert_eq!(
        rejudged(&settled),
        vec![(
            incident_ids(&posted)[0],
            Blame::Ambiguous {
                unmet: vec![Condition::ChangedSource]
            }
        )]
    );
}

#[test]
fn r5_두_버튼_중_고른_것이_거부되면_다른_것도_다시_고를_수_있다() {
    let mut incidents = incidents();
    let posted = judged(
        &mut incidents,
        ambiguous(),
        Nature::Burst,
        backend_deploy(),
        T0,
    );
    let id = incident_ids(&posted)[0];
    let approved = approve(&mut incidents, id, rollback(), T0 + 60, T0 + 120);
    let rejected = Outcome::Rejected {
        reason: "totp mismatch".to_owned(),
    };
    finish(&mut incidents, &written(&approved)[0], rejected, T0 + 200);

    let restart = approve(
        &mut incidents,
        id,
        ProposedAction::RestartBackend,
        T0 + 60,
        T0 + 210,
    );

    assert_eq!(written(&restart).len(), 1);
}
