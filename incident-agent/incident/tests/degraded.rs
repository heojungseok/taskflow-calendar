mod common;

use analyzer::Nature;
use common::*;
use incident::{Command, Event, Incidents};

fn open_degraded(incidents: &mut Incidents) -> u64 {
    let commands = receive(incidents, vec![alert("backend", T0)], T0);
    let mut out = Vec::new();
    for command in &commands {
        if let Command::Analyze { batch, alerts } = command {
            let mut reports = reports(alerts, true);
            for report in &mut reports {
                report.degraded = true;
                report.nature = Nature::Burst;
            }
            out.extend(
                incidents
                    .handle(
                        Event::Analyzed {
                            batch: *batch,
                            reports,
                            last_deploy: None,
                        },
                        T0 + 60,
                    )
                    .unwrap(),
            );
        }
    }
    incident_ids(&out)[0]
}

#[test]
fn f8_기능_저하_사건은_기다려도_재시작이나_되돌리기를_제안하지_않는다() {
    let mut incidents = incidents();
    open_degraded(&mut incidents);

    let tick = incidents.handle(Event::Tick, T0 + 2_000).unwrap();

    assert!(proposals(&tick).is_empty());
}

#[test]
fn f9_기능_저하_표시는_별도_테이블에_남고_스키마_버전은_그대로다() {
    let path =
        std::env::temp_dir().join(format!("incident-degraded-{}.sqlite3", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let mut incidents = Incidents::open(&path, settings()).unwrap();
        open_degraded(&mut incidents);
    }

    let conn = rusqlite::Connection::open(&path).unwrap();
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM incident_degraded", [], |r| r.get(0))
        .unwrap();
    assert_eq!((version, rows), (1, 1));
    let _ = std::fs::remove_file(&path);
}
