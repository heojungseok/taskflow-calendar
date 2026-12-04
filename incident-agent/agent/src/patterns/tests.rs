use std::cell::RefCell;

use analyzer::{LogLine, SeenPattern, Service, log_pattern};
use contract::GitSha;
use incident::{Deploy, DeployScope};
use rusqlite::Connection;
use tempfile::TempDir;

use super::*;

const DAY: u64 = 86_400;
const NOW: u64 = 100 * DAY + 3_600;
const NPE: &str = "ERROR c.t.p.TaskSearchService : NullPointerException for task 101";

fn line(at_unix: u64, text: &str) -> LogLine {
    LogLine {
        service: Service::new("backend"),
        at_unix,
        text: text.to_owned(),
    }
}

fn fingerprint(text: &str) -> String {
    log_pattern(text).unwrap().fingerprint
}

fn deploy(digit: char, at_unix: u64) -> Deploy {
    let sha = GitSha::try_from(digit.to_string().repeat(40)).unwrap();
    Deploy {
        sha: sha.clone(),
        previous_sha: sha,
        scope: DeployScope::Backend,
        at_unix,
    }
}

fn open(dir: &TempDir) -> Patterns {
    Patterns::open(&dir.path().join("patterns.sqlite3")).unwrap()
}

fn loki(lines: Vec<LogLine>) -> impl Fn((u64, u64)) -> Option<Vec<LogLine>> {
    move |(from, to)| {
        Some(
            lines
                .iter()
                .filter(|l| (from..to).contains(&l.at_unix))
                .cloned()
                .collect(),
        )
    }
}

struct Row {
    first_seen: i64,
    last_seen: i64,
    sample: String,
    first_deploy_sha: Option<String>,
    to_fix: bool,
}

fn db(dir: &TempDir) -> Connection {
    Connection::open(dir.path().join("patterns.sqlite3")).unwrap()
}

fn row(dir: &TempDir, text: &str) -> Row {
    db(dir)
        .query_row(
            "SELECT first_seen, last_seen, sample, first_deploy_sha, to_fix FROM patterns WHERE fingerprint = ?1",
            [fingerprint(text)],
            |r| {
                Ok(Row {
                    first_seen: r.get(0)?,
                    last_seen: r.get(1)?,
                    sample: r.get(2)?,
                    first_deploy_sha: r.get(3)?,
                    to_fix: r.get(4)?,
                })
            },
        )
        .unwrap()
}

fn daily(dir: &TempDir, text: &str) -> Vec<(i64, i64)> {
    let conn = db(dir);
    let mut stmt = conn
        .prepare("SELECT day, count FROM daily WHERE fingerprint = ?1 ORDER BY day")
        .unwrap();
    stmt.query_map([fingerprint(text)], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn pattern_count(dir: &TempDir) -> i64 {
    db(dir)
        .query_row("SELECT COUNT(*) FROM patterns", [], |r| r.get(0))
        .unwrap()
}

fn day(at_unix: u64) -> i64 {
    i64::try_from(at_unix / DAY).unwrap()
}

#[test]
fn 처음_마지막_시각_일별_건수_처음_배포_sha를_기록하고_7일_건수로_돌려준다() {
    let dir = tempfile::tempdir().unwrap();
    let lines = vec![
        line(NOW - 3 * DAY, NPE),
        line(NOW - DAY, NPE),
        line(NOW - 120, NPE),
    ];
    let mut patterns = open(&dir);

    patterns.sync(loki(lines), NOW, Some(&deploy('a', NOW - 4 * DAY)));

    let recorded = row(&dir, NPE);
    assert_eq!(
        (recorded.first_seen, recorded.last_seen),
        (
            i64::try_from(NOW - 3 * DAY).unwrap(),
            i64::try_from(NOW - 120).unwrap()
        )
    );
    assert_eq!(recorded.first_deploy_sha, Some("a".repeat(40)));
    assert!(!recorded.to_fix);
    assert_eq!(
        daily(&dir, NPE),
        vec![(day(NOW - 3 * DAY), 1), (day(NOW - DAY), 1), (day(NOW), 1)]
    );
    assert_eq!(
        patterns.seen_before(NOW - 30),
        Some(vec![SeenPattern {
            fingerprint: fingerprint(NPE),
            count_7d: 2,
        }])
    );
    assert_eq!(patterns.seen_before(NOW - 3 * DAY), Some(Vec::new()));
}

#[test]
fn 값만_다른_같은_오류는_한_패턴이다() {
    let dir = tempfile::tempdir().unwrap();
    let lines = vec![
        line(NOW - 300, NPE),
        line(
            NOW - 200,
            "ERROR c.t.p.TaskSearchService : NullPointerException for task 202",
        ),
        line(NOW - 100, "WARN  c.t.a.LlmClient : timed out after 30s"),
    ];

    open(&dir).sync(loki(lines), NOW, None);

    assert_eq!(pattern_count(&dir), 2);
    assert_eq!(daily(&dir, NPE), vec![(day(NOW), 2)]);
}

#[test]
fn 대표_줄은_가려서_남긴다() {
    let dir = tempfile::tempdir().unwrap();
    let text = "ERROR c.t.i.OAuthService : refresh failed for visitor@example.com token=a1b2a1b2a1b2a1b2a1b2c3";

    open(&dir).sync(loki(vec![line(NOW - 120, text)]), NOW, None);

    let sample = row(&dir, text).sample;
    assert!(
        sample.starts_with("ERROR c.t.i.OAuthService : refresh failed"),
        "{sample}"
    );
    assert!(!sample.contains("visitor@example.com"), "{sample}");
    assert!(!sample.contains("a1b2a1b2a1b2a1b2a1b2c3"), "{sample}");
}

#[test]
fn 처음_나온_배포_sha는_바뀌지_않고_배포_전에_나온_패턴은_비운다() {
    let dir = tempfile::tempdir().unwrap();
    let older = "ERROR c.t.c.CalendarOutboxWorker : sync failed";
    let lines = vec![
        line(NOW - 3 * DAY, older),
        line(NOW - DAY, NPE),
        line(NOW - 200, NPE),
        line(NOW - 100, older),
    ];
    let mut patterns = open(&dir);

    patterns.sync(
        loki(lines.clone()),
        NOW - DAY + 120,
        Some(&deploy('a', NOW - 2 * DAY)),
    );
    patterns.sync(loki(lines), NOW, Some(&deploy('b', NOW - 600)));

    assert_eq!(row(&dir, NPE).first_deploy_sha, Some("a".repeat(40)));
    assert_eq!(row(&dir, older).first_deploy_sha, None);
}

#[test]
fn 비어_있으면_14일을_채우고_다시_열면_마지막_기록_이후만_채운다() {
    let dir = tempfile::tempdir().unwrap();
    let lines = vec![
        line(NOW - 13 * DAY, NPE),
        line(NOW - 120, NPE),
        line(NOW + 300, NPE),
    ];
    let asked = RefCell::new(Vec::new());
    let recording = |span: (u64, u64)| {
        asked.borrow_mut().push(span);
        loki(lines.clone())(span)
    };

    open(&dir).sync(recording, NOW, None);
    let first_start = asked.borrow().iter().map(|(from, _)| *from).min();
    asked.borrow_mut().clear();
    open(&dir).sync(recording, NOW + 600, None);

    assert_eq!(first_start, Some(NOW - 14 * DAY));
    assert!(
        asked.borrow().iter().all(|(from, _)| *from >= NOW - 60),
        "{asked:?}"
    );
    assert_eq!(daily(&dir, NPE), vec![(day(NOW), 2)]);
}

#[test]
fn 되돌리기_실험_오류는_기록하지_않는다() {
    let dir = tempfile::tempdir().unwrap();
    let lines = vec![
        line(
            NOW - DAY,
            "ERROR c.t.c.RollbackDrillFailure : drill failure #1",
        ),
        line(
            NOW - DAY,
            "ERROR c.t.c.RollbackExperimentErrorLog : experiment error",
        ),
        line(
            NOW - 120,
            "WARN  c.t.c.GlobalExceptionHandler : No static resource api/RollbackDrillX",
        ),
        line(NOW - 120, NPE),
    ];

    open(&dir).sync(loki(lines), NOW, None);

    assert_eq!(pattern_count(&dir), 2);
}

#[test]
fn 고칠_거리로_표시한다() {
    let dir = tempfile::tempdir().unwrap();
    let patterns = {
        let mut patterns = open(&dir);
        patterns.sync(loki(vec![line(NOW - 120, NPE)]), NOW, None);
        patterns
    };

    patterns.mark_to_fix(&[fingerprint(NPE).as_str()]);

    assert!(row(&dir, NPE).to_fix);
}

#[test]
fn 처음_채우기가_실패하면_이력이_없다() {
    let dir = tempfile::tempdir().unwrap();
    let mut patterns = open(&dir);

    assert!(!patterns.sync(|_| None, NOW, None));
    assert_eq!(patterns.seen_before(NOW), None);
}

#[test]
fn 채우기가_중간에_끊기면_끝나지_않았다고_알린다() {
    let dir = tempfile::tempdir().unwrap();
    let mut patterns = open(&dir);
    let fails_after_a_week = |(from, to): (u64, u64)| {
        (from < NOW - 7 * DAY)
            .then(|| loki(Vec::new())((from, to)))
            .flatten()
    };

    assert!(!patterns.sync(fails_after_a_week, NOW, None));
    assert!(patterns.sync(loki(Vec::new()), NOW, None));
}

#[test]
fn 한_번에_받는_줄_수가_상한에_닿으면_구간을_나눠_다시_받는다() {
    let dir = tempfile::tempdir().unwrap();
    let lines: Vec<LogLine> = (0..6_000).map(|i| line(NOW - DAY + 10 * i, NPE)).collect();
    let capped = move |span: (u64, u64)| {
        let mut found = loki(lines.clone())(span)?;
        found.truncate(crate::loki::MAX_LINES);
        Some(found)
    };

    assert!(open(&dir).sync(capped, NOW, None));

    let total: i64 = daily(&dir, NPE).iter().map(|(_, count)| count).sum();
    assert_eq!(total, 6_000);
}

#[test]
fn 오래_안_보인_패턴과_지난_일별_건수는_지운다() {
    let dir = tempfile::tempdir().unwrap();
    let old = "ERROR c.t.c.CalendarOutboxWorker : sync failed";
    let mut patterns = open(&dir);
    patterns.sync(
        loki(vec![
            line(NOW - 13 * DAY, old),
            line(NOW - 13 * DAY, NPE),
            line(NOW - 120, NPE),
        ]),
        NOW,
        None,
    );

    patterns.sync(loki(Vec::new()), NOW + 2 * DAY, None);

    assert_eq!(pattern_count(&dir), 1);
    assert_eq!(daily(&dir, NPE), vec![(day(NOW), 1)]);
}

#[test]
fn 파일을_열_수_없으면_none이다() {
    let dir = tempfile::tempdir().unwrap();

    assert!(Patterns::open(dir.path()).is_none());
}
