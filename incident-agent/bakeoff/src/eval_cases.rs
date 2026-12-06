use analyzer::{Alert, Evidence};

use crate::scenarios::Scenario;
use crate::variants::variants;

const REFUSED: &str = "db-connection-refused.md";
const POOL: &str = "db-connection-pool-exhausted.md";
const NPE: &str = "unexpected-null-pointer.md";

const EXPECTED: [(&str, Option<&str>); 12] = [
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
];
const VARIANT_BASES: [&str; 3] = ["db-down", "db-lock-pool-exhausted", "deploy-sort-npe"];

pub(crate) const BASE: &str = "기본";
pub(crate) const VARIANT: &str = "변형";

pub(crate) struct EvalCase {
    pub(crate) name: String,
    pub(crate) kind: &'static str,
    pub(crate) alerts: Vec<Alert>,
    pub(crate) now: u64,
    pub(crate) evidence: Evidence,
    pub(crate) expected: Option<&'static str>,
}

pub(crate) fn build(scenarios: &[Scenario]) -> Vec<EvalCase> {
    let mut cases = Vec::new();
    for scenario in scenarios {
        let Some((_, expected)) = EXPECTED.iter().find(|(name, _)| *name == scenario.name) else {
            continue;
        };
        cases.push(case(
            scenario,
            scenario.name.clone(),
            BASE,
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
    cases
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
