use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension};

use crate::IncidentError;
use crate::db::{col, col_opt};
use crate::error::{Fail, Res};

pub struct IncidentReader {
    conn: Connection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncidentSummary {
    pub id: u64,
    pub opened_at: u64,
    pub alerts: Vec<String>,
    pub cause: Option<String>,
    pub deploy_scope: Option<String>,
    pub verdict: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertInfo {
    pub name: String,
    pub service: String,
    pub starts_at: u64,
    pub resolved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalInfo {
    pub kind: String,
    pub target_sha: Option<String>,
    pub state: String,
    pub outcome: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeployInfo {
    pub sha: String,
    pub previous_sha: Option<String>,
    pub scope: Option<String>,
    pub at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameInfo {
    pub state: String,
    pub unmet: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncidentBundle {
    pub id: u64,
    pub opened_at: u64,
    pub grounded: bool,
    pub cause: Option<String>,
    pub evidence: Option<String>,
    pub note: String,
    pub summary: String,
    pub deploy: Option<DeployInfo>,
    pub restart_executed_at: Option<u64>,
    pub verdict: Option<String>,
    pub actual_cause: Option<String>,
    pub nature: Option<String>,
    pub degraded: bool,
    pub blame: Option<BlameInfo>,
    pub alerts: Vec<AlertInfo>,
    pub proposals: Vec<ProposalInfo>,
}

impl IncidentReader {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, IncidentError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(path, flags).map_err(Fail::from)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(Fail::from)?;
        Ok(Self { conn })
    }

    pub fn recent(&self, limit: usize) -> Result<Vec<IncidentSummary>, IncidentError> {
        Ok(self.recent_rows(limit)?)
    }

    pub fn bundle(&self, id: u64) -> Result<Option<IncidentBundle>, IncidentError> {
        Ok(self.bundle_row(id)?)
    }

    fn recent_rows(&self, limit: usize) -> Res<Vec<IncidentSummary>> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = self.conn.prepare(
            "SELECT id, opened_at, model_cause, deploy_scope, verdict FROM incidents \
             ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], |row| {
            Ok(IncidentSummary {
                id: col(row, 0)?,
                opened_at: col(row, 1)?,
                alerts: Vec::new(),
                cause: row.get(2)?,
                deploy_scope: row.get(3)?,
                verdict: row.get(4)?,
            })
        })?;
        let mut summaries = rows.collect::<Result<Vec<_>, _>>()?;
        for summary in &mut summaries {
            summary.alerts = self.alert_names(summary.id)?;
        }
        Ok(summaries)
    }

    fn alert_names(&self, incident: u64) -> Res<Vec<String>> {
        let mut statement = self
            .conn
            .prepare("SELECT DISTINCT name FROM alerts WHERE incident = ?1 ORDER BY name")?;
        let id = i64::try_from(incident).map_err(|_| Fail::Range("incident id"))?;
        let names = statement.query_map([id], |row| row.get(0))?;
        Ok(names.collect::<Result<Vec<String>, _>>()?)
    }

    fn bundle_row(&self, id: u64) -> Res<Option<IncidentBundle>> {
        let key = i64::try_from(id).map_err(|_| Fail::Range("incident id"))?;
        let found = self
            .conn
            .query_row(
                "SELECT opened_at, grounded, model_cause, model_evidence, analysis_note, summary, \
                 deploy_sha, deploy_previous_sha, deploy_scope, deploy_at, restart_executed_at, \
                 verdict, actual_cause FROM incidents WHERE id = ?1",
                [key],
                |row| {
                    let deploy = row
                        .get::<_, Option<String>>(6)?
                        .map(|sha| -> rusqlite::Result<DeployInfo> {
                            Ok(DeployInfo {
                                sha,
                                previous_sha: row.get(7)?,
                                scope: row.get(8)?,
                                at: col_opt(row, 9)?,
                            })
                        })
                        .transpose()?;
                    Ok(IncidentBundle {
                        id,
                        opened_at: col(row, 0)?,
                        grounded: row.get::<_, i64>(1)? != 0,
                        cause: row.get(2)?,
                        evidence: row.get(3)?,
                        note: row.get(4)?,
                        summary: row.get(5)?,
                        deploy,
                        restart_executed_at: col_opt(row, 10)?,
                        verdict: row.get(11)?,
                        actual_cause: row.get(12)?,
                        nature: None,
                        degraded: false,
                        blame: None,
                        alerts: Vec::new(),
                        proposals: Vec::new(),
                    })
                },
            )
            .optional()?;
        let Some(mut bundle) = found else {
            return Ok(None);
        };
        bundle.nature = self.optional_text("incident_natures", "nature", key)?;
        bundle.degraded = self.has_row("incident_degraded", key)?;
        bundle.blame = self.blame(key)?;
        bundle.alerts = self.alerts(key)?;
        bundle.proposals = self.proposals(key)?;
        Ok(Some(bundle))
    }

    fn table_exists(&self, table: &str) -> Res<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    fn optional_text(&self, table: &str, column: &str, incident: i64) -> Res<Option<String>> {
        if !self.table_exists(table)? {
            return Ok(None);
        }
        let sql = format!("SELECT {column} FROM {table} WHERE incident = ?1");
        Ok(self
            .conn
            .query_row(&sql, [incident], |row| row.get(0))
            .optional()?)
    }

    fn has_row(&self, table: &str, incident: i64) -> Res<bool> {
        if !self.table_exists(table)? {
            return Ok(false);
        }
        let sql = format!("SELECT count(*) FROM {table} WHERE incident = ?1");
        let count: i64 = self.conn.query_row(&sql, [incident], |row| row.get(0))?;
        Ok(count > 0)
    }

    fn blame(&self, incident: i64) -> Res<Option<BlameInfo>> {
        if !self.table_exists("incident_blames")? {
            return Ok(None);
        }
        Ok(self
            .conn
            .query_row(
                "SELECT state, unmet FROM incident_blames WHERE incident = ?1",
                [incident],
                |row| {
                    Ok(BlameInfo {
                        state: row.get(0)?,
                        unmet: row.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    fn alerts(&self, incident: i64) -> Res<Vec<AlertInfo>> {
        let mut statement = self.conn.prepare(
            "SELECT name, service, starts_at, resolved FROM alerts WHERE incident = ?1 ORDER BY id",
        )?;
        let rows = statement.query_map([incident], |row| {
            Ok(AlertInfo {
                name: row.get(0)?,
                service: row.get(1)?,
                starts_at: col(row, 2)?,
                resolved: row.get::<_, i64>(3)? != 0,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    fn proposals(&self, incident: i64) -> Res<Vec<ProposalInfo>> {
        let mut statement = self.conn.prepare(
            "SELECT kind, target_sha, state, outcome FROM proposals WHERE incident = ?1 ORDER BY id",
        )?;
        let rows = statement.query_map([incident], |row| {
            Ok(ProposalInfo {
                kind: row.get(0)?,
                target_sha: row.get(1)?,
                state: row.get(2)?,
                outcome: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}
