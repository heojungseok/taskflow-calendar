use std::path::Path;
use std::time::Duration;

use analyzer::{LogLine, SeenPattern, log_pattern};
use incident::Deploy;

use crate::loki::MAX_LINES;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

const DAY: u64 = 86_400;
const BACKFILL_DAYS: u64 = 14;
const KEEP_DAILY_DAYS: u64 = 8;
const LATE_LINE_SECS: u64 = 60;
const MIN_SPLIT_SECS: u64 = 60;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const DRILL_MARKERS: [&str; 2] = ["RollbackDrill", "RollbackExperiment"];
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS patterns(
    fingerprint TEXT PRIMARY KEY,
    first_seen INTEGER NOT NULL,
    last_seen INTEGER NOT NULL,
    sample TEXT NOT NULL,
    first_deploy_sha TEXT,
    to_fix INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS daily(
    fingerprint TEXT NOT NULL,
    day INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY(fingerprint, day)
);
CREATE TABLE IF NOT EXISTS sync_state(
    id INTEGER PRIMARY KEY CHECK (id = 1),
    synced_until INTEGER NOT NULL
);";

pub(crate) struct Patterns {
    conn: Connection,
}

fn to_i64(value: u64) -> rusqlite::Result<i64> {
    i64::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, i64::MAX))
}

fn report<T>(what: &str, result: rusqlite::Result<T>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            crate::syslog::line(&format!("patterns {what} failed: {error}"));
            None
        }
    }
}

fn record(tx: &Transaction<'_>, line: &LogLine, deploy: Option<&Deploy>) -> rusqlite::Result<()> {
    let Some(pattern) = log_pattern(&line.text) else {
        return Ok(());
    };
    let logger = pattern.fingerprint.split(" : ").next().unwrap_or_default();
    if DRILL_MARKERS.iter().any(|marker| logger.contains(marker)) {
        return Ok(());
    }
    let at = to_i64(line.at_unix)?;
    let sha = deploy
        .filter(|d| line.at_unix >= d.at_unix)
        .map(|d| d.sha.as_str().to_owned());
    tx.execute(
        "INSERT INTO patterns(fingerprint, first_seen, last_seen, sample, first_deploy_sha)
         VALUES (?1, ?2, ?2, ?3, ?4)
         ON CONFLICT(fingerprint) DO UPDATE SET
            first_seen = MIN(first_seen, excluded.first_seen),
            last_seen = MAX(last_seen, excluded.last_seen)",
        params![pattern.fingerprint, at, pattern.sample, sha],
    )?;
    tx.execute(
        "INSERT INTO daily(fingerprint, day, count) VALUES (?1, ?2, 1)
         ON CONFLICT(fingerprint, day) DO UPDATE SET count = count + 1",
        params![pattern.fingerprint, at / to_i64(DAY)?],
    )?;
    Ok(())
}

impl Patterns {
    pub(crate) fn open(path: &Path) -> Option<Self> {
        let opened = Connection::open(path).and_then(|conn| {
            conn.busy_timeout(BUSY_TIMEOUT)?;
            conn.execute_batch(SCHEMA)?;
            Ok(conn)
        });
        report("open", opened).map(|conn| Self { conn })
    }

    fn synced_until(&self) -> rusqlite::Result<Option<u64>> {
        let stored: Option<i64> = self
            .conn
            .query_row(
                "SELECT synced_until FROM sync_state WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(stored.and_then(|value| u64::try_from(value).ok()))
    }

    fn write_span(
        &mut self,
        lines: &[LogLine],
        span: (u64, u64),
        deploy: Option<&Deploy>,
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        for line in lines
            .iter()
            .filter(|l| (span.0..span.1).contains(&l.at_unix))
        {
            record(&tx, line, deploy)?;
        }
        tx.execute(
            "INSERT INTO sync_state(id, synced_until) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET synced_until = excluded.synced_until",
            [to_i64(span.1)?],
        )?;
        tx.commit()
    }

    pub(crate) fn sync(
        &mut self,
        fetch: impl Fn((u64, u64)) -> Option<Vec<LogLine>>,
        now_unix: u64,
        deploy: Option<&Deploy>,
    ) -> bool {
        let Some(stored) = report("sync state read", self.synced_until()) else {
            return false;
        };
        let until = now_unix.saturating_sub(LATE_LINE_SECS);
        let mut from = stored.unwrap_or_else(|| now_unix.saturating_sub(BACKFILL_DAYS * DAY));
        let mut to = from.saturating_add(DAY).min(until);
        while from < until {
            let Some(lines) = fetch((from, to)) else {
                crate::syslog::line("patterns sync stopped: log fetch failed");
                return false;
            };
            if lines.len() >= MAX_LINES && to - from > MIN_SPLIT_SECS {
                to = from + (to - from) / 2;
                continue;
            }
            if report("sync write", self.write_span(&lines, (from, to), deploy)).is_none() {
                return false;
            }
            from = to;
            to = from.saturating_add(DAY).min(until);
        }
        report("prune", self.prune(now_unix)).is_some()
    }

    fn prune(&self, now_unix: u64) -> rusqlite::Result<()> {
        let oldest_day = to_i64(now_unix / DAY)? - to_i64(KEEP_DAILY_DAYS)?;
        let oldest_seen = to_i64(now_unix.saturating_sub(BACKFILL_DAYS * DAY))?;
        self.conn
            .execute("DELETE FROM daily WHERE day < ?1", [oldest_day])?;
        self.conn.execute(
            "DELETE FROM daily WHERE fingerprint IN (SELECT fingerprint FROM patterns WHERE last_seen < ?1)",
            [oldest_seen],
        )?;
        self.conn
            .execute("DELETE FROM patterns WHERE last_seen < ?1", [oldest_seen])?;
        Ok(())
    }

    fn query_seen(&self, from_unix: u64) -> rusqlite::Result<Option<Vec<SeenPattern>>> {
        if self.synced_until()?.is_none() {
            return Ok(None);
        }
        let from_day = to_i64(from_unix / DAY)?;
        let mut stmt = self.conn.prepare(
            "SELECT p.fingerprint, COALESCE(SUM(d.count), 0)
             FROM patterns p
             LEFT JOIN daily d ON d.fingerprint = p.fingerprint
                AND d.day >= ?2 - 7 AND d.day < ?2
             WHERE p.first_seen < ?1
             GROUP BY p.fingerprint ORDER BY p.fingerprint",
        )?;
        let rows = stmt.query_map(params![to_i64(from_unix)?, from_day], |r| {
            let count: i64 = r.get(1)?;
            Ok(SeenPattern {
                fingerprint: r.get(0)?,
                count_7d: u64::try_from(count).unwrap_or(0),
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map(Some)
    }

    pub(crate) fn seen_before(&self, from_unix: u64) -> Option<Vec<SeenPattern>> {
        report("seen_before", self.query_seen(from_unix)).flatten()
    }

    pub(crate) fn mark_to_fix(&self, fingerprints: &[&str]) {
        for fingerprint in fingerprints {
            let marked = self.conn.execute(
                "UPDATE patterns SET to_fix = 1 WHERE fingerprint = ?1",
                [fingerprint],
            );
            report("mark_to_fix", marked);
        }
    }
}

#[cfg(test)]
mod tests;
