use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use analyzer::Knowledge;
use contract::DiscordUserId;
use incident::{Incidents, Settings};
use rusqlite::Connection;

use crate::Sources;

pub(crate) fn scratch_dir(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let unique = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mcp-{}-{unique}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(crate) fn sources(name: &str) -> Sources {
    let dir = scratch_dir(name);
    let db_path = dir.join("agent.sqlite3");
    let settings = Settings {
        owner: DiscordUserId::try_from("1234567890".to_owned()).unwrap(),
        daily_limit: 20,
        restart_after_secs: 900,
        burst_restart_after_secs: 300,
        button_ttl_secs: 600,
        rollback_window_secs: 86_400,
        recurrence_window_secs: 1_800,
    };
    drop(Incidents::open(&db_path, settings).unwrap());
    let drafts_dir = dir.join("drafts");
    std::fs::create_dir_all(&drafts_dir).unwrap();
    Sources {
        db_path,
        knowledge: Knowledge::default(),
        drafts_dir,
        journal_path: dir.join("journal.tsv"),
    }
}

pub(crate) fn insert_incident(sources: &Sources, opened_at: i64, cause: &str, alert: &str) -> u64 {
    let conn = Connection::open(&sources.db_path).unwrap();
    conn.execute(
        "INSERT INTO incidents(opened_at, day, grounded, model_cause, model_evidence, analysis_note, summary) \
         VALUES (?1, 1, 1, ?2, '근거 문장', '메모', '- 새 에러: c.t.A')",
        (opened_at, cause),
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO alerts(name, service, starts_at, received_at, incident) VALUES (?1, 'backend', ?2, ?2, ?3)",
        (alert, opened_at, id),
    )
    .unwrap();
    u64::try_from(id).unwrap()
}
