use std::fs;
use std::path::Path;

use crate::scenario_expect::{Expectation, parse};
use crate::scenarios::Scenario;

pub(crate) const EXPECTATIONS: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/scenarios/expectations.json");

pub(crate) fn load_scenarios() -> Result<Vec<Scenario>, String> {
    let mut scenarios = crate::scenarios::all();
    scenarios.extend(crate::cases::load(Path::new(crate::cases::CASES_DIR))?);
    Ok(scenarios)
}

pub(crate) fn load_expectations() -> Result<Vec<Expectation>, String> {
    let json =
        fs::read_to_string(EXPECTATIONS).map_err(|error| format!("{EXPECTATIONS}: {error}"))?;
    parse(&json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retrieval::repository_knowledge;
    use crate::scenario_report::{evaluate, problems, render};

    #[test]
    fn every_scenario_matches_its_expectation_or_is_a_declared_known_gap() {
        let rows = evaluate(
            &load_scenarios().unwrap(),
            &load_expectations().unwrap(),
            &repository_knowledge().unwrap(),
        )
        .unwrap();

        let found = problems(&rows);

        assert!(found.is_empty(), "{found:?}\n{}", render(&rows));
    }
}
