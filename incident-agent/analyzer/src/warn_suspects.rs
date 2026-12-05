use crate::fingerprint::fingerprint_any_level;
use crate::increase::increased_error;
use crate::logline::{Level, parse_log};
use crate::model::{Alert, ErrorGroup, Evidence, LogLine, Suspect, Window};
use crate::new_error::{first_seen, group_lines};

const WARN_SURGE_ALERT: &str = "backend warn surge";
const STARTUP_THREAD: &str = "main";
const HIBERNATE_JDBC_ERROR_LOGGER: &str = "org.hibernate.orm.jdbc.error";
const VISITOR_ERROR_LOGGERS: [&str; 4] = [
    "GlobalExceptionHandler",
    "GoogleOAuthController",
    "DemoIpLimiter",
    "LlmUserQuota",
];
const SYMPTOM_METRICS: [&str; 2] = ["http_5xx_per_second", "http_p95_seconds"];

pub(crate) fn warn_suspects(
    alerts: &[Alert],
    evidence: &Evidence,
    window: &Window,
) -> Vec<Suspect> {
    if alerts.is_empty() || !alerts.iter().all(|alert| alert.name == WARN_SURGE_ALERT) {
        return Vec::new();
    }
    let groups = group_lines(
        evidence.logs.iter().filter(|l| is_surge_warn(l)),
        fingerprint_any_level,
    );
    let (seen, new): (Vec<ErrorGroup>, Vec<ErrorGroup>) = groups.into_iter().partition(|group| {
        evidence
            .patterns
            .iter()
            .any(|seen| seen.fingerprint == group.fingerprint)
    });
    first_seen(&new)
        .map(|group| Suspect::NewWarning {
            group: group.clone(),
        })
        .into_iter()
        .chain(
            increased_error(seen, evidence, window)
                .map(|(group, count_7d)| Suspect::IncreasedWarning { group, count_7d }),
        )
        .collect()
}

pub(crate) fn is_degraded(alerts: &[Alert], suspects: &[Suspect]) -> bool {
    !alerts.is_empty()
        && alerts.iter().all(|alert| alert.name == WARN_SURGE_ALERT)
        && !suspects.iter().any(|suspect| match suspect {
            Suspect::NewError { .. } | Suspect::IncreasedError { .. } => true,
            Suspect::FirstChangedMetric { name, .. } => SYMPTOM_METRICS.contains(&name.as_str()),
            _ => false,
        })
}

fn is_surge_warn(line: &LogLine) -> bool {
    parse_log(&line.text).is_some_and(|entry| {
        entry.level == Level::Warn
            && entry.thread != Some(STARTUP_THREAD)
            && entry.logger != HIBERNATE_JDBC_ERROR_LOGGER
            && !VISITOR_ERROR_LOGGERS
                .iter()
                .any(|class| entry.logger.ends_with(class))
    })
}
