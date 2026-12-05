use crate::commit::{logger_class, origin_class};
use crate::model::{
    Blame, Condition, DeployFacts, ErrorGroup, Evidence, MetricSeries, Nature, Suspect,
};

const PROXIMITY_SECS: u64 = 300;
const EXTERNAL_CLASS_PREFIXES: [&str; 4] = [
    "GoogleCalendarClient",
    "GoogleOAuthService",
    "Llm",
    "Ollama",
];
const EXTERNAL_METRIC: &str = "llm_failures_5m";
const INFRA_METRICS: [&str; 4] = [
    "pg_connection_ratio",
    "hikari_pending",
    "jvm_heap_ratio",
    "backend_memory_bytes",
];
const HEALTHY_METRICS: [&str; 2] = ["http_5xx_per_second", "http_p95_seconds"];
const UP_METRIC: &str = "backend_up";

pub(crate) fn blame_of(evidence: &Evidence, suspects: &[Suspect], nature: Nature) -> Blame {
    let Some(deploy) = &evidence.deploy else {
        return Blame::NotDeploy;
    };
    if deploy.settled_at_unix.is_some() && !deploy.rollbackable {
        return Blame::NotDeploy;
    }
    let unmet = unmet_conditions(evidence, deploy, suspects, nature);
    let both_open = [Condition::FirstSeenInDeploy, Condition::ChangedSource]
        .iter()
        .all(|condition| unmet.contains(condition));
    if both_open {
        return Blame::NotDeploy;
    }
    match (deploy.settled_at_unix, unmet.is_empty()) {
        (None, _) => Blame::Pending {
            unmet,
            deploy_sha: deploy.sha.clone(),
        },
        (Some(_), true) => Blame::Certain,
        (Some(_), false) => Blame::Ambiguous { unmet },
    }
}

fn unmet_conditions(
    evidence: &Evidence,
    deploy: &DeployFacts,
    suspects: &[Suspect],
    nature: Nature,
) -> Vec<Condition> {
    let checks = [
        (
            Condition::FirstSeenInDeploy,
            suspects
                .iter()
                .any(|s| matches!(s, Suspect::NewError { .. })),
        ),
        (
            Condition::ChangedSource,
            suspects
                .iter()
                .any(|s| matches!(s, Suspect::RelatedCommit { .. })),
        ),
        (Condition::Proximity, is_close(deploy, suspects)),
        (Condition::External, !external(evidence, suspects)),
        (Condition::Infra, infra_healthy(&evidence.metrics)),
        (Condition::HealthyBefore, healthy_before(&deploy.before)),
        (Condition::Burst, nature == Nature::Burst),
    ];
    checks
        .into_iter()
        .filter(|(_, met)| !met)
        .map(|(condition, _)| condition)
        .collect()
}

fn is_close(deploy: &DeployFacts, suspects: &[Suspect]) -> bool {
    let Some(settled) = deploy.settled_at_unix else {
        return true;
    };
    suspects
        .iter()
        .find_map(|suspect| match suspect {
            Suspect::NewError { first, .. } => Some(first.first_seen_unix),
            Suspect::IncreasedError { group, .. } => Some(group.first_seen_unix),
            _ => None,
        })
        .is_some_and(|first_seen| {
            deploy.observing_since_unix <= first_seen && first_seen <= settled + PROXIMITY_SECS
        })
}

fn below_floor(series: &MetricSeries) -> bool {
    series.points.iter().all(|(_, value)| *value < series.floor)
}

fn healthy_before(before: &[MetricSeries]) -> bool {
    let read = |name: &str| {
        before
            .iter()
            .find(|series| series.name == name && !series.points.is_empty())
    };
    let up = read(UP_METRIC).is_some_and(|series| {
        series
            .points
            .iter()
            .all(|(_, value)| *value >= series.floor)
    });
    up && HEALTHY_METRICS
        .iter()
        .all(|name| read(name).is_some_and(below_floor))
}

fn external(evidence: &Evidence, suspects: &[Suspect]) -> bool {
    suspects.iter().any(|suspect| match suspect {
        Suspect::FirstChangedMetric { name, .. } => name == EXTERNAL_METRIC,
        _ => suspected_groups(suspect).any(|group| from_external_class(evidence, group)),
    })
}

fn from_external_class(evidence: &Evidence, group: &ErrorGroup) -> bool {
    [logger_class(group), origin_class(evidence, group)]
        .into_iter()
        .flatten()
        .any(|class| EXTERNAL_CLASS_PREFIXES.iter().any(|p| class.starts_with(p)))
}

fn suspected_groups(suspect: &Suspect) -> impl Iterator<Item = &ErrorGroup> {
    let groups = match suspect {
        Suspect::NewError {
            first,
            most_frequent,
        } => [Some(first), most_frequent.as_ref()],
        Suspect::IncreasedError { group, .. } => [Some(group), None],
        _ => [None, None],
    };
    groups.into_iter().flatten()
}

fn infra_healthy(metrics: &[MetricSeries]) -> bool {
    metrics
        .iter()
        .filter(|series| INFRA_METRICS.contains(&series.name.as_str()))
        .all(below_floor)
}
