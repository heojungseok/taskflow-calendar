mod common;

use std::path::PathBuf;

use common::*;
use incident::{ErrorKind, IncidentReader, Incidents};
use rusqlite::Connection;

fn db_path(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "incident-read-{}-{unique}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("agent.sqlite3")
}

fn stored(name: &str) -> (PathBuf, u64) {
    let path = db_path(name);
    let mut incidents = Incidents::open(&path, settings()).unwrap();
    let id = open_backend(&mut incidents, true, None);
    (path, id)
}

fn insert_incident(path: &PathBuf, opened_at: i64, cause: &str) {
    Connection::open(path)
        .unwrap()
        .execute(
            "INSERT INTO incidents(opened_at, day, grounded, model_cause, analysis_note, summary) \
             VALUES (?1, 1, 1, ?2, 'note', 'summary')",
            (opened_at, cause),
        )
        .unwrap();
}

#[test]
fn missing_database_is_an_error_and_is_not_created() {
    let path = db_path("missing");

    let error = IncidentReader::open(&path).err().expect("error");

    assert_eq!(error.kind(), ErrorKind::Storage);
    assert!(!path.exists());
}

#[test]
fn recent_lists_the_newest_incidents_first_up_to_the_limit_with_their_alert_names() {
    let (path, id) = stored("recent");
    insert_incident(&path, 2_000_000_000, "두 번째");
    insert_incident(&path, 2_000_000_100, "세 번째");
    let reader = IncidentReader::open(&path).unwrap();

    let all = reader.recent(10).unwrap();
    let two = reader.recent(2).unwrap();

    assert_eq!(all.len(), 3);
    assert_eq!(all[0].cause.as_deref(), Some("세 번째"));
    assert_eq!(all[1].cause.as_deref(), Some("두 번째"));
    assert_eq!(all[2].id, id);
    assert_eq!(all[2].alerts, [alert("backend", T0).name]);
    assert_eq!(two.len(), 2);
}

#[test]
fn bundle_collects_the_incident_its_alerts_and_proposals_and_missing_ids_are_none() {
    let (path, id) = stored("bundle");
    let reader = IncidentReader::open(&path).unwrap();

    let bundle = reader.bundle(id).unwrap().expect("bundle");

    assert_eq!(bundle.id, id);
    assert!(bundle.grounded);
    assert_eq!(bundle.cause.as_deref(), Some("검색 null 처리 누락"));
    assert_eq!(bundle.evidence.as_deref(), Some("NPE 반복"));
    assert_eq!(bundle.alerts.len(), 1);
    assert_eq!(bundle.alerts[0].service, "backend");
    assert!(!bundle.alerts[0].resolved);
    assert_eq!(bundle.nature.as_deref(), Some("unknown"));
    assert!(reader.bundle(id + 100).unwrap().is_none());
}

#[test]
fn databases_without_the_later_tables_still_read() {
    let (path, id) = stored("old-schema");
    let writer = Connection::open(&path).unwrap();
    for table in ["incident_natures", "incident_degraded", "incident_blames"] {
        writer.execute(&format!("DROP TABLE {table}"), []).unwrap();
    }
    let reader = IncidentReader::open(&path).unwrap();

    let bundle = reader.bundle(id).unwrap().expect("bundle");

    assert_eq!(bundle.nature, None);
    assert!(!bundle.degraded);
    assert!(bundle.blame.is_none());
}

#[test]
fn degraded_and_blamed_incidents_report_them() {
    let (path, id) = stored("degraded");
    let writer = Connection::open(&path).unwrap();
    writer
        .execute(
            "INSERT INTO incident_degraded(incident) VALUES (?1)",
            [id as i64],
        )
        .unwrap();
    writer
        .execute(
            "INSERT OR REPLACE INTO incident_blames(incident, state, unmet, deploy_sha) \
             VALUES (?1, 'ambiguous', 'burst,infra', NULL)",
            [id as i64],
        )
        .unwrap();
    let reader = IncidentReader::open(&path).unwrap();

    let bundle = reader.bundle(id).unwrap().expect("bundle");

    assert!(bundle.degraded);
    let blame = bundle.blame.expect("blame");
    assert_eq!(blame.state, "ambiguous");
    assert_eq!(blame.unmet, "burst,infra");
}
