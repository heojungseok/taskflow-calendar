use analyzer::Condition;
use rusqlite::{Connection, OptionalExtension, params};

use crate::db::{col, db};
use crate::error::Res;

const ROLLBACK_MEMORY_SECS: u64 = 7 * 86_400;

pub(crate) struct Pending {
    pub(crate) incident: u64,
    pub(crate) unmet: Vec<Condition>,
    pub(crate) certain_after_settling: bool,
}

pub(crate) fn keys(unmet: &[Condition]) -> String {
    let keys: Vec<&str> = unmet.iter().map(|c| c.key()).collect();
    keys.join(",")
}

fn conditions(keys: &str) -> Vec<Condition> {
    keys.split(',').filter_map(Condition::from_key).collect()
}

pub(crate) fn save(
    conn: &Connection,
    incident: u64,
    state: &str,
    unmet: &str,
    deploy_sha: Option<&str>,
) -> Res<()> {
    conn.execute(
        "INSERT OR REPLACE INTO incident_blames(incident, state, unmet, deploy_sha) \
         VALUES (?1, ?2, ?3, ?4)",
        params![db(incident)?, state, unmet, deploy_sha],
    )?;
    Ok(())
}

pub(crate) fn holds_restart(conn: &Connection, incident: u64, pending_expired: bool) -> Res<bool> {
    let state: Option<String> = conn
        .query_row(
            "SELECT state FROM incident_blames WHERE incident = ?1",
            [db(incident)?],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match state.as_deref() {
        None | Some("expired") => false,
        Some(pending) if pending.starts_with("pending_") => {
            if pending_expired {
                save_state(conn, incident, "expired")?;
            }
            !pending_expired
        }
        Some(_) => true,
    })
}

fn save_state(conn: &Connection, incident: u64, state: &str) -> Res<()> {
    conn.execute(
        "UPDATE incident_blames SET state = ?2 WHERE incident = ?1",
        params![db(incident)?, state],
    )?;
    Ok(())
}

pub(crate) fn pending_unsettled(conn: &Connection, deploy_sha: &str) -> Res<Vec<Pending>> {
    let mut statement = conn.prepare(
        "SELECT b.incident, b.state, b.unmet FROM incident_blames b \
         WHERE b.state IN ('pending_certain', 'pending_ambiguous') AND b.deploy_sha = ?1 \
         AND EXISTS(SELECT 1 FROM alerts a WHERE a.incident = b.incident AND a.resolved = 0) \
         ORDER BY b.incident",
    )?;
    let rows = statement.query_map([deploy_sha], |row| {
        let state: String = row.get(1)?;
        let unmet: String = row.get(2)?;
        Ok(Pending {
            incident: col(row, 0)?,
            unmet: conditions(&unmet)
                .into_iter()
                .filter(|c| *c != Condition::Proximity)
                .collect(),
            certain_after_settling: state == "pending_certain",
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub(crate) fn rolled_back_recently(conn: &Connection, target_sha: &str, now: u64) -> Res<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM proposals WHERE kind = 'rollback' AND target_sha = ?1 \
         AND state = 'closed' AND outcome = 'executed' AND issued_at >= ?2)",
        params![target_sha, db(now.saturating_sub(ROLLBACK_MEMORY_SECS))?],
        |r| r.get(0),
    )?)
}
