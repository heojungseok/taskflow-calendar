use crate::Sources;
use crate::store::{failure, open};
use crate::text::{BANNER, bounded, clean, kst};

const DEFAULT_LIMIT: u32 = 10;
const MAX_LIMIT: u32 = 20;
const MAX_TEXT_CHARS: usize = 200;

pub(crate) fn recent_issues(sources: &Sources, limit: Option<u32>) -> Result<String, String> {
    let limit = limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(format!("limit은 1~{MAX_LIMIT} 사이여야 한다"));
    }
    let incidents = open(sources)?
        .recent(usize::try_from(limit).unwrap_or(1))
        .map_err(|error| failure("읽을 수 없다", &error))?;
    if incidents.is_empty() {
        return Ok(format!("{BANNER}\n사건 기록이 없다"));
    }
    let mut lines = vec![
        BANNER.to_owned(),
        format!("최근 사건 {}건 (최신순)", incidents.len()),
    ];
    for incident in incidents {
        let mut line = format!(
            "#{} · {} · 알림 {}",
            incident.id,
            kst(incident.opened_at),
            clean(&incident.alerts.join(", "), MAX_TEXT_CHARS)
        );
        if let Some(cause) = &incident.cause {
            line.push_str(&format!(
                " · 원인(모델 추정) {}",
                clean(cause, MAX_TEXT_CHARS)
            ));
        }
        if let Some(scope) = &incident.deploy_scope {
            line.push_str(&format!(" · 직전 배포 {}", clean(scope, MAX_TEXT_CHARS)));
        }
        if let Some(verdict) = &incident.verdict {
            line.push_str(&format!(" · 판정 {}", clean(verdict, MAX_TEXT_CHARS)));
        }
        lines.push(line);
    }
    Ok(bounded(lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{insert_incident, sources};
    use crate::text::BANNER;

    #[test]
    fn lists_the_newest_incidents_first_with_the_data_banner_on_top() {
        let sources = sources("recent");
        insert_incident(&sources, 1_764_139_122, "첫 원인", "error logs");
        insert_incident(
            &sources,
            1_764_201_600,
            "둘째\n원인",
            "backend metrics collection down",
        );

        let text = recent_issues(&sources, None).unwrap();

        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], BANNER);
        assert_eq!(lines[1], "최근 사건 2건 (최신순)");
        assert_eq!(
            lines[2],
            "#2 · 2025-11-27 09:00 · 알림 backend metrics collection down · 원인(모델 추정) 둘째 원인"
        );
        assert_eq!(
            lines[3],
            "#1 · 2025-11-26 15:38 · 알림 error logs · 원인(모델 추정) 첫 원인"
        );
    }

    #[test]
    fn limit_is_one_to_twenty_and_an_empty_history_says_so() {
        let sources = sources("recent-limit");

        assert!(
            recent_issues(&sources, None)
                .unwrap()
                .contains("사건 기록이 없다")
        );
        for bad in [0, 21] {
            let error = recent_issues(&sources, Some(bad)).unwrap_err();
            assert!(error.contains("1~20"), "{bad}: {error}");
        }
        insert_incident(&sources, 1_764_139_122, "원인", "a");
        insert_incident(&sources, 1_764_139_123, "원인", "b");
        let text = recent_issues(&sources, Some(1)).unwrap();
        assert!(text.contains("최근 사건 1건"), "{text}");
    }

    #[test]
    fn a_missing_database_is_an_error_message_not_a_new_file() {
        let mut sources = sources("recent-missing");
        sources.db_path = sources.db_path.with_file_name("none.sqlite3");

        let error = recent_issues(&sources, None).unwrap_err();

        assert!(error.contains("사건 저장소"), "{error}");
        assert!(
            !error.contains(sources.db_path.to_str().unwrap()),
            "{error}"
        );
        assert!(!error.contains("none.sqlite3"), "{error}");
        assert!(!sources.db_path.exists());
    }
}
