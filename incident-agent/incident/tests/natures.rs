mod common;

use analyzer::Nature;
use common::*;
use incident::{Command, Deploy, DeployScope, Event, Incidents, ProposedAction};

fn open_with(incidents: &mut Incidents, nature: Nature) -> u64 {
    open_after(incidents, nature, None)
}

fn open_after(incidents: &mut Incidents, nature: Nature, last_deploy: Option<Deploy>) -> u64 {
    let commands = receive(incidents, vec![alert("backend", T0)], T0);
    let mut out = Vec::new();
    for command in &commands {
        if let Command::Analyze { batch, alerts } = command {
            let mut reports = reports(alerts, true);
            for report in &mut reports {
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
                        T0 + 60,
                    )
                    .unwrap(),
            );
        }
    }
    incident_ids(&out)[0]
}

fn restart_proposed(incidents: &mut Incidents, now: u64) -> bool {
    proposals(&incidents.handle(Event::Tick, now).unwrap())
        .iter()
        .any(|(_, action, _)| *action == ProposedAction::RestartBackend)
}

#[test]
fn burst_incident_gets_a_restart_proposal_after_five_minutes() {
    let mut burst = incidents();
    open_with(&mut burst, Nature::Burst);
    let mut unknown = incidents();
    open_with(&mut unknown, Nature::Unknown);

    assert!(!restart_proposed(&mut burst, T0 + 240));
    assert!(restart_proposed(&mut burst, T0 + 300));
    assert!(!restart_proposed(&mut unknown, T0 + 300));
}

#[test]
fn periodic_incident_gets_no_restart_proposal() {
    let mut incidents = incidents();
    open_with(&mut incidents, Nature::Periodic);

    assert!(!restart_proposed(&mut incidents, T0 + 960));
    assert!(!restart_proposed(&mut incidents, T0 + 3_000));
}

#[test]
fn periodic_incident_after_a_recent_deploy_keeps_the_restart_then_rollback_path() {
    let mut incidents = incidents();
    open_after(
        &mut incidents,
        Nature::Periodic,
        deploy(DeployScope::Backend, T0 - 600),
    );

    assert!(!restart_proposed(&mut incidents, T0 + 600));
    assert!(restart_proposed(&mut incidents, T0 + 960));
}

#[test]
fn unknown_incident_keeps_the_fifteen_minute_wait() {
    let mut incidents = incidents();
    open_with(&mut incidents, Nature::Unknown);

    assert!(!restart_proposed(&mut incidents, T0 + 600));
    assert!(restart_proposed(&mut incidents, T0 + 960));
}

#[test]
fn file_from_before_natures_opens_and_its_incidents_are_unknown() {
    let path =
        std::env::temp_dir().join(format!("incident-natures-{}.sqlite3", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let mut incidents = Incidents::open(&path, settings()).unwrap();
        open_with(&mut incidents, Nature::Burst);
    }
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("DROP TABLE incident_natures;")
        .unwrap();

    let mut reopened = Incidents::open(&path, settings()).unwrap();

    assert!(!restart_proposed(&mut reopened, T0 + 300));
    assert!(restart_proposed(&mut reopened, T0 + 960));
    let _ = std::fs::remove_file(&path);
}
