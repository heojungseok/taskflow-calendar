mod common;

use analyzer::{Blame, Nature};
use common::blame::*;
use common::*;
use contract::Outcome;
use incident::{Command, DeployScope, Event, Incidents, Notice, ProposedAction};

#[test]
fn d10_확실하면_재시작을_거치지_않고_바로_되돌리기를_제안한다() {
    let mut incidents = incidents();

    let posted = judged(
        &mut incidents,
        Blame::Certain,
        Nature::Burst,
        backend_deploy(),
        T0,
    );
    let tick = incidents.handle(Event::Tick, T0 + 400).unwrap();

    let id = incident_ids(&posted)[0];
    assert_eq!(proposals(&posted), vec![(id, rollback(), T0 + 60)]);
    assert!(proposals(&tick).is_empty());
}

#[test]
fn d11_애매하고_폭발형이면_되돌리기와_재시작을_한_번에_고르게_한다() {
    for action in [rollback(), ProposedAction::RestartBackend] {
        let mut incidents = incidents();
        let posted = judged(
            &mut incidents,
            ambiguous(),
            Nature::Burst,
            backend_deploy(),
            T0,
        );
        let id = incident_ids(&posted)[0];

        assert_eq!(choices(&posted), vec![(id, rollback(), T0 + 60)]);
        assert!(proposals(&posted).is_empty());
        let approved = approve(&mut incidents, id, action.clone(), T0 + 60, T0 + 120);
        assert_eq!(written(&approved).len(), 1, "{action:?}");
    }
}

#[test]
fn d12_애매하고_주기형이면_버튼을_주지_않는다() {
    let mut incidents = incidents();

    let posted = judged(
        &mut incidents,
        ambiguous(),
        Nature::Periodic,
        backend_deploy(),
        T0,
    );
    let tick = incidents.handle(Event::Tick, T0 + 960).unwrap();

    assert!(choices(&posted).is_empty());
    assert!(proposals(&posted).is_empty());
    assert!(proposals(&tick).is_empty());
}

#[test]
fn d13_둘_중_하나를_승인하면_다른_제안은_닫힌다() {
    let mut incidents = incidents();
    let posted = judged(
        &mut incidents,
        ambiguous(),
        Nature::Burst,
        backend_deploy(),
        T0,
    );
    let id = incident_ids(&posted)[0];

    approve(&mut incidents, id, rollback(), T0 + 60, T0 + 120);
    let second = approve(
        &mut incidents,
        id,
        ProposedAction::RestartBackend,
        T0 + 60,
        T0 + 130,
    );

    assert!(written(&second).is_empty());
}

#[test]
fn d14_일주일_안에_같은_대상으로_되돌린_적이_있으면_확실을_애매로_낮춘다() {
    let mut incidents = incidents();
    let first = judged(
        &mut incidents,
        Blame::Certain,
        Nature::Burst,
        backend_deploy(),
        T0,
    );
    let id = incident_ids(&first)[0];
    let approved = approve(&mut incidents, id, rollback(), T0 + 60, T0 + 120);
    finish(
        &mut incidents,
        &written(&approved)[0],
        Outcome::Executed {},
        T0 + 300,
    );
    incidents
        .handle(Event::AlertsResolved(vec![alert("backend", T0)]), T0 + 400)
        .unwrap();

    let later = T0 + 3 * 86_400;
    let again = judged(
        &mut incidents,
        Blame::Certain,
        Nature::Burst,
        deploy(DeployScope::Backend, later - 600),
        later,
    );

    assert!(proposals(&again).is_empty());
    assert_eq!(choices(&again).len(), 1);
}

#[test]
fn d15_판정은_별도_테이블에_남고_스키마_버전은_그대로다() {
    let path = std::env::temp_dir().join(format!("incident-blames-{}.sqlite3", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let mut incidents = Incidents::open(&path, settings()).unwrap();
        judged(
            &mut incidents,
            ambiguous(),
            Nature::Burst,
            backend_deploy(),
            T0,
        );
    }

    let conn = rusqlite::Connection::open(&path).unwrap();
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM incident_blames", [], |r| r.get(0))
        .unwrap();
    assert_eq!((version, rows), (1, 1));
    let _ = std::fs::remove_file(&path);
}

fn manual(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|c| matches!(c, Command::Post(Notice::ManualOnly { .. })))
}

fn resolve_then_recur(incidents: &mut Incidents, at: u64) -> Vec<Command> {
    incidents
        .handle(Event::AlertsResolved(vec![alert("backend", T0)]), at)
        .unwrap();
    receive(incidents, vec![alert("backend", at + 60)], at + 60)
}

#[test]
fn e1_애매해서_재시작을_골랐는데_이어지면_되돌리기를_제안한다() {
    let mut incidents = incidents();
    let posted = judged(
        &mut incidents,
        ambiguous(),
        Nature::Burst,
        backend_deploy(),
        T0,
    );
    let id = incident_ids(&posted)[0];
    let approved = approve(
        &mut incidents,
        id,
        ProposedAction::RestartBackend,
        T0 + 60,
        T0 + 120,
    );
    finish(
        &mut incidents,
        &written(&approved)[0],
        Outcome::Executed {},
        T0 + 150,
    );

    let recurred = resolve_then_recur(&mut incidents, T0 + 300);

    assert_eq!(
        proposals(&recurred)
            .into_iter()
            .map(|p| p.1)
            .collect::<Vec<_>>(),
        vec![rollback()]
    );
}

#[test]
fn e3_되돌린_뒤에도_이어지면_더_제안하지_않고_사람에게_넘긴다() {
    let mut incidents = incidents();
    let posted = judged(
        &mut incidents,
        Blame::Certain,
        Nature::Burst,
        backend_deploy(),
        T0,
    );
    let id = incident_ids(&posted)[0];
    let approved = approve(&mut incidents, id, rollback(), T0 + 60, T0 + 120);
    finish(
        &mut incidents,
        &written(&approved)[0],
        Outcome::Executed {},
        T0 + 150,
    );

    let recurred = resolve_then_recur(&mut incidents, T0 + 300);

    assert!(proposals(&recurred).is_empty());
    assert!(manual(&recurred));
}
