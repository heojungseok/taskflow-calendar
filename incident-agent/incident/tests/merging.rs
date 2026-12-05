mod common;

use analyzer::Nature;
use common::blame::{ambiguous, approve, backend_deploy, choices, judged_alert, rollback};
use common::*;
use incident::{ButtonState, Command, Event, Incidents, Notice};

fn analyzes(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|c| matches!(c, Command::Analyze { .. }))
}

fn manual_for(commands: &[Command], target: u64) -> bool {
    commands.iter().any(
        |c| matches!(c, Command::Post(Notice::ManualOnly { incident, .. }) if *incident == target),
    )
}

fn five_xx(at: u64) -> analyzer::Alert {
    alert_named("backend 5xx", "backend", at)
}

#[test]
fn g9_사건이_열린_뒤_10분_안에_온_같은_서비스_알림은_그_사건에_붙고_알린다() {
    let mut incidents = incidents();
    let opened = open_backend(&mut incidents, true, None);

    let joined = receive(&mut incidents, vec![five_xx(T0 + 90)], T0 + 120);
    incidents
        .handle(Event::AlertsResolved(vec![alert("backend", T0)]), T0 + 300)
        .unwrap();
    let tick = incidents.handle(Event::Tick, T0 + 960).unwrap();

    assert!(!analyzes(&joined));
    assert!(joined.iter().any(|c| matches!(
        c,
        Command::Post(Notice::AlertJoined { incident, .. }) if *incident == opened
    )));
    assert_eq!(proposals(&tick).len(), 1);
}

#[test]
fn g9_분석_중에_온_같은_서비스_알림은_그_분석이_연_사건에_붙는다() {
    let mut incidents = incidents();
    let first = receive(&mut incidents, vec![alert("backend", T0)], T0);

    let during = receive(&mut incidents, vec![five_xx(T0 + 20)], T0 + 30);
    let posted = analyze_all(&mut incidents, &first, true, None, T0 + 60);
    incidents
        .handle(Event::AlertsResolved(vec![alert("backend", T0)]), T0 + 300)
        .unwrap();
    let tick = incidents.handle(Event::Tick, T0 + 960).unwrap();

    assert!(!analyzes(&during));
    assert_eq!(incident_ids(&posted).len(), 1);
    assert_eq!(proposals(&tick).len(), 1);
}

#[test]
fn g9_10분이_지났거나_다른_서비스거나_사건이_풀렸으면_새로_분석한다() {
    let mut late = incidents();
    open_backend(&mut late, true, None);
    let after_window = receive(&mut late, vec![five_xx(T0 + 600)], T0 + 661);

    let mut other = incidents();
    open_backend(&mut other, true, None);
    let other_service = receive(&mut other, vec![alert("nginx", T0 + 90)], T0 + 120);

    let mut settled = incidents();
    open_backend(&mut settled, true, None);
    settled
        .handle(Event::AlertsResolved(vec![alert("backend", T0)]), T0 + 100)
        .unwrap();
    let after_resolved = receive(&mut settled, vec![five_xx(T0 + 110)], T0 + 120);

    assert!(analyzes(&after_window));
    assert!(analyzes(&other_service));
    assert!(analyzes(&after_resolved));
}

fn opened_with(edit: impl Fn(&mut analyzer::Report)) -> Incidents {
    let mut incidents = incidents();
    let commands = receive(&mut incidents, vec![alert("backend", T0)], T0);
    analyze_all_with(&mut incidents, &commands, true, None, T0 + 60, edit);
    incidents
}

#[test]
fn g9_기능_저하나_주기형으로_본_사건에는_붙이지_않고_새로_분석한다() {
    let mut degraded = opened_with(|report| report.degraded = true);
    let mut periodic = opened_with(|report| report.nature = Nature::Periodic);

    assert!(analyzes(&receive(
        &mut degraded,
        vec![five_xx(T0 + 90)],
        T0 + 120
    )));
    assert!(analyzes(&receive(
        &mut periodic,
        vec![five_xx(T0 + 90)],
        T0 + 120
    )));
}

fn two_judged_incidents(incidents: &mut Incidents) -> ((u64, u64), (u64, u64)) {
    let first = judged_alert(
        incidents,
        alert("backend", T0),
        ambiguous(),
        Nature::Burst,
        backend_deploy(),
        T0,
    );
    let second = judged_alert(
        incidents,
        alert("nginx", T0 + 60),
        ambiguous(),
        Nature::Burst,
        backend_deploy(),
        T0 + 60,
    );
    let (a, _, a_issued) = choices(&first).remove(0);
    let (b, _, b_issued) = choices(&second).remove(0);
    ((a, a_issued), (b, b_issued))
}

fn roll_back_in(incidents: &mut Incidents, incident: u64, issued: u64) -> Vec<Command> {
    let approved = approve(incidents, incident, rollback(), issued, T0 + 200);
    let request = written(&approved).remove(0);
    finish(
        incidents,
        &request,
        contract::Outcome::Executed {},
        T0 + 220,
    )
}

#[test]
fn g10_다른_사건에서_조치가_실행되면_열린_버튼을_닫고_그_사건을_알린다() {
    let mut incidents = incidents();
    let ((a, a_issued), (b, b_issued)) = two_judged_incidents(&mut incidents);

    let done = roll_back_in(&mut incidents, b, b_issued);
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

#[test]
fn g10_다른_사건에서_되돌린_뒤에도_알림이_이어지면_되돌리기를_다시_내지_않고_수동_안내한다() {
    let mut incidents = incidents();
    let ((a, _), (b, b_issued)) = two_judged_incidents(&mut incidents);
    roll_back_in(&mut incidents, b, b_issued);

    let tick = incidents.handle(Event::Tick, T0 + 220 + 900).unwrap();

    assert!(manual_for(&tick, a));
    assert!(
        !proposals(&tick)
            .iter()
            .any(|(incident, _, _)| *incident == a)
    );
}

#[test]
fn g10_조치가_실행된_뒤에는_진행_중인_다른_사건에_재시작을_새로_내지_않는다() {
    let mut incidents = incidents();
    let waiting = open_backend(&mut incidents, true, None);
    let judged = judged_alert(
        &mut incidents,
        alert("nginx", T0 + 60),
        ambiguous(),
        Nature::Burst,
        backend_deploy(),
        T0 + 60,
    );
    let (b, _, b_issued) = choices(&judged).remove(0);
    roll_back_in(&mut incidents, b, b_issued);

    let tick = incidents.handle(Event::Tick, T0 + 960).unwrap();

    assert!(
        !proposals(&tick)
            .iter()
            .any(|(incident, _, _)| *incident == waiting)
    );
}

#[test]
fn g9_같은_서비스_알림_둘이_report_둘로_나뉘면_사건도_둘이다() {
    let mut incidents = incidents();
    let errors = alert("backend", T0);
    let slow = alert_named("slow", "backend", T0);
    let commands = receive(&mut incidents, vec![errors.clone(), slow.clone()], T0);
    let batch = commands
        .iter()
        .find_map(|c| match c {
            Command::Analyze { batch, .. } => Some(*batch),
            _ => None,
        })
        .unwrap();
    let mut split = reports(&[errors], true);
    split.extend(reports(&[slow], true));

    let posted = incidents
        .handle(
            Event::Analyzed {
                batch,
                reports: split,
                last_deploy: None,
            },
            T0 + 60,
        )
        .unwrap();

    assert_eq!(incident_ids(&posted).len(), 2);
}

#[test]
fn g10_되돌린_뒤_다시_배포한_버전의_재발은_되돌리기를_다시_제안한다() {
    let mut incidents = incidents();
    let ((_, _), (b, b_issued)) = two_judged_incidents(&mut incidents);
    roll_back_in(&mut incidents, b, b_issued);
    incidents
        .handle(
            Event::AlertsResolved(vec![alert("backend", T0), alert("nginx", T0 + 60)]),
            T0 + 1_000,
        )
        .unwrap();
    let later = T0 + 10_000;
    let commands = receive(
        &mut incidents,
        vec![alert_named("again", "backend", later)],
        later,
    );
    let posted = analyze_all(
        &mut incidents,
        &commands,
        true,
        deploy(incident::DeployScope::Backend, later - 600),
        later + 60,
    );
    let redeployed = incident_ids(&posted)[0];
    let tick = incidents.handle(Event::Tick, later + 960).unwrap();
    let (_, action, issued) = proposals(&tick).remove(0);
    let approved = incidents
        .handle(
            approval(redeployed, action, OWNER, CODE, issued),
            later + 970,
        )
        .unwrap();
    finish(
        &mut incidents,
        &written(&approved).remove(0),
        contract::Outcome::Executed {},
        later + 990,
    );

    let recurred = incidents.handle(Event::Tick, later + 990 + 900).unwrap();

    assert!(
        proposals(&recurred)
            .iter()
            .any(|(incident, action, _)| { *incident == redeployed && *action == rollback() })
    );
}
