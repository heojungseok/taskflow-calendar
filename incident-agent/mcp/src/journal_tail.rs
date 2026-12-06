use crate::Sources;
use crate::text::{BANNER, bounded, clean};

const DEFAULT_ROWS: u32 = 10;
const MAX_ROWS: u32 = 50;
const FIELD_CHARS: usize = 60;
const SHA_CHARS: usize = 12;
const MASKED_ROW: &str = "(형식이 다른 줄)";

pub(crate) fn deploy_journal_tail(sources: &Sources, rows: Option<u32>) -> Result<String, String> {
    let rows = rows.unwrap_or(DEFAULT_ROWS);
    if !(1..=MAX_ROWS).contains(&rows) {
        return Err(format!("rows는 1~{MAX_ROWS} 사이여야 한다"));
    }
    let body = std::fs::read_to_string(&sources.journal_path)
        .map_err(|error| format!("배포 기록을 읽을 수 없다: {}", error.kind()))?;
    let all: Vec<&str> = body.lines().filter(|line| !line.is_empty()).collect();
    let keep = usize::try_from(rows).unwrap_or(1).min(all.len());
    let mut lines = vec![
        BANNER.to_owned(),
        format!("배포 기록 마지막 {keep}줄 (오래된 순)"),
    ];
    lines.extend(all[all.len() - keep..].iter().map(|line| render(line)));
    Ok(bounded(lines.join("\n")))
}

fn render(line: &str) -> String {
    let fields: Vec<&str> = line.split('\t').collect();
    let [time, sha, status, scope, _, _] = fields[..] else {
        return MASKED_ROW.to_owned();
    };
    let sha: String = sha.chars().take(SHA_CHARS).collect();
    format!(
        "{} · {} · {} · {}",
        clean(time, FIELD_CHARS),
        clean(&sha, FIELD_CHARS),
        clean(status, FIELD_CHARS),
        clean(scope, FIELD_CHARS)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::sources;
    use crate::text::BANNER;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn journal(name: &str, body: &str) -> Sources {
        let sources = sources(name);
        std::fs::write(&sources.journal_path, body).unwrap();
        sources
    }

    #[test]
    fn shows_the_last_rows_oldest_first_without_the_attempt_and_hash_columns() {
        let sources = journal(
            "tail",
            &format!(
                "2025-11-26T01:00:00Z\t{A}\tsuccess\tfull\t1\tsecret-hash\n\
                 2025-11-26T02:00:00Z\t{B}\tdeployment-running\tbackend\t2\tother\n\
                 2025-11-26T03:00:00Z\t{A}\tsuccess\tbackend\t3\tmore\n"
            ),
        );

        let text = deploy_journal_tail(&sources, Some(2)).unwrap();

        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], BANNER);
        assert_eq!(lines[1], "배포 기록 마지막 2줄 (오래된 순)");
        assert_eq!(
            lines[2],
            "2025-11-26T02:00:00Z · bbbbbbbbbbbb · deployment-running · backend"
        );
        assert_eq!(
            lines[3],
            "2025-11-26T03:00:00Z · aaaaaaaaaaaa · success · backend"
        );
        assert!(!text.contains("secret-hash"), "{text}");
    }

    #[test]
    fn rows_must_have_exactly_the_six_columns_the_controller_writes() {
        let sources = journal(
            "tail-columns",
            &format!(
                "2025-11-26T01:00:00Z\t{A}\tsuccess\tfull\t1\n\
                 2025-11-26T02:00:00Z\t{A}\tsuccess\tfull\t1\th\textra\n\
                 2025-11-26T03:00:00Z\t{A}\tsuccess\tfull\t1\th\n"
            ),
        );

        let text = deploy_journal_tail(&sources, None).unwrap();

        assert_eq!(text.matches("(형식이 다른 줄)").count(), 2, "{text}");
        assert!(
            text.contains("2025-11-26T03:00:00Z · aaaaaaaaaaaa · success · full"),
            "{text}"
        );
    }

    #[test]
    fn count_is_one_to_fifty_unreadable_files_error_and_odd_rows_are_masked() {
        let sources = journal(
            "tail-odd",
            &format!("한 줄만\n2025-11-26T01:00:00Z\t{A}\tsuccess\tfull\t1\th\n"),
        );

        for bad in [0, 51] {
            let error = deploy_journal_tail(&sources, Some(bad)).unwrap_err();
            assert!(error.contains("1~50"), "{bad}: {error}");
        }
        let text = deploy_journal_tail(&sources, None).unwrap();
        assert!(text.contains("(형식이 다른 줄)"), "{text}");
        assert!(!text.contains("한 줄만"), "{text}");

        let mut missing = journal("tail-missing", "");
        missing.journal_path = missing.journal_path.with_file_name("none.tsv");
        let error = deploy_journal_tail(&missing, None).unwrap_err();
        assert!(error.contains("배포 기록"), "{error}");
    }
}
