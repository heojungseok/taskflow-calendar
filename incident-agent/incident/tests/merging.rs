mod common;

use analyzer::Nature;
use common::blame::{ambiguous, approve, backend_deploy, choices, judged_alert, rollback};
use common::*;
use incident::{ButtonState, Command, Event, Notice};

fn analyzes(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|c| matches!(c, Command::Analyze { .. }))
}

#[test]
fn g9_같은_서비스의_다른_알림이_사건이_열린_뒤_10분_안에_오면_그_사건에_붙는다() {
    let mut incidents = incidents();
    open_backend(&mut incidents, true, None);

    let joined = receive(
        &mut incidents,
        vec![alert_named("backend 5xx", "backend", T0 + 90)],
        T0 + 120,
    );
    incidents
        .handle(Event::AlertsResolved(vec![alert("backend", T0)]), T0 + 300)
        .unwrap();
    let tick = incidents.handle(Event::Tick, T0 + 960).unwrap();

    assert!(!analyzes(&joined));
    assert_eq!(proposals(&tick).len(), 1);
}

#[test]
fn g9_10분이_지났거나_다른_서비스거나_사건이_풀렸으면_새로_분석한다() {
    let mut late = incidents();
    open_backend(&mut late, true, None);
    let after_window = receive(
        &mut late,
        vec![alert_named("backend 5xx", "backend", T0 + 600)],
        T0 + 661,
    );

    let mut other = incidents();
    open_backend(&mut other, true, None);
    let other_service = receive(&mut other, vec![alert("nginx", T0 + 90)], T0 + 120);

    let mut settled = incidents();
    open_backend(&mut settled, true, None);
    settled
        .handle(Event::AlertsResolved(vec![alert("backend", T0)]), T0 + 100)
        .unwrap();
    let after_resolved = receive(
        &mut settled,
        vec![alert_named("backend 5xx", "backend", T0 + 110)],
        T0 + 120,
    );

    assert!(analyzes(&after_window));
    assert!(analyzes(&other_service));
    assert!(analyzes(&after_resolved));
}

#[test]
fn g10_다른_사건에서_조치가_실행되면_열린_버튼을_닫고_그_사건을_알린다() {
    let mut incidents = incidents();
    let first = judged_alert(
        &mut incidents,
        alert("backend", T0),
        ambiguous(),
        Nature::Burst,
        backend_deploy(),
        T0,
    );
    let second = judged_alert(
        &mut incidents,
        alert("nginx", T0 + 60),
        ambiguous(),
        Nature::Burst,
        backend_deploy(),
        T0 + 60,
    );
    let (a, _, a_issued) = choices(&first).remove(0);
    let (b, action, b_issued) = choices(&second).remove(0);

    let approved = approve(&mut incidents, b, action, b_issued, T0 + 200);
    let request = written(&approved).remove(0);
    let done = finish(
        &mut incidents,
        &request,
        contract::Outcome::Executed {},
        T0 + 220,
    );
    let late = approve(&mut incidents, a, rollback(), a_issued, T0 + 230);

    assert!(done.iter().any(|c| matches!(
        c,
        Command::Post(Notice::ProposalState {
            incident,
            issued_at_unix,
            state: ButtonState::Superseded { by },
        }) if *incident == a && *issued_at_unix == a_issued && *by == b
    )));
    assert!(written(&late).is_empty());
}
