use analyzer::{Alert, Evidence};

use crate::scenarios::Scenario;
use crate::variants::variants;

const REFUSED: &str = "db-connection-refused.md";
const POOL: &str = "db-connection-pool-exhausted.md";
const NPE: &str = "unexpected-null-pointer.md";
const EMBEDDING: &str = "task-search-embedding-schema-missing.md";
const EXCHANGE: &str = "google-oauth-token-exchange-failed.md";

const EXPECTED: [(&str, Option<&str>); 15] = [
    ("db-down", Some(REFUSED)),
    ("db-lock-pool-exhausted", Some(POOL)),
    ("deploy-sort-npe", Some(NPE)),
    ("backend-down", None),
    ("demo-traffic-spike", None),
    ("db-pool-exhausted", Some(POOL)),
    ("deploy-npe", Some(NPE)),
    ("heap-oom", None),
    ("disk-full", None),
    ("flyway-checksum", None),
    ("unknown-latency-broken-pipe", None),
    ("unknown-cpu-no-logs", None),
    ("embedding-schema-missing", Some(EMBEDDING)),
    ("google-exchange-failed", Some(EXCHANGE)),
    ("redis-down", None),
];
const VARIANT_BASES: [&str; 3] = ["db-down", "db-lock-pool-exhausted", "deploy-sort-npe"];

const SYNTHETIC: [&str; 7] = [
    "db-pool-exhausted",
    "deploy-npe",
    "heap-oom",
    "disk-full",
    "flyway-checksum",
    "unknown-latency-broken-pipe",
    "unknown-cpu-no-logs",
];

pub(crate) const REPRO: &str = "재현";
pub(crate) const SYNTHETIC_KIND: &str = "합성";
pub(crate) const VARIANT: &str = "변형";

pub(crate) struct EvalCase {
    pub(crate) name: String,
    pub(crate) kind: &'static str,
    pub(crate) alerts: Vec<Alert>,
    pub(crate) now: u64,
    pub(crate) evidence: Evidence,
    pub(crate) expected: Option<&'static str>,
}

pub(crate) fn build(scenarios: &[Scenario]) -> Result<Vec<EvalCase>, String> {
    let mut cases = Vec::new();
    for scenario in scenarios {
        let Some((_, expected)) = EXPECTED.iter().find(|(name, _)| *name == scenario.name) else {
            return Err(format!("평가 정답표에 없는 사례: {}", scenario.name));
        };
        let kind = if SYNTHETIC.contains(&scenario.name.as_str()) {
            SYNTHETIC_KIND
        } else {
            REPRO
        };
        cases.push(case(
            scenario,
            scenario.name.clone(),
            kind,
            &scenario.evidence,
            *expected,
        ));
        if VARIANT_BASES.contains(&scenario.name.as_str()) {
            for (label, evidence) in variants(&scenario.evidence) {
                let name = format!("{} · {label}", scenario.name);
                cases.push(case(scenario, name, VARIANT, &evidence, *expected));
            }
        }
    }
    Ok(cases)
}

fn case(
    scenario: &Scenario,
    name: String,
    kind: &'static str,
    evidence: &Evidence,
    expected: Option<&'static str>,
) -> EvalCase {
    EvalCase {
        name,
        kind,
        alerts: scenario.alerts(),
        now: scenario.now,
        evidence: evidence.clone(),
        expected,
    }
}
