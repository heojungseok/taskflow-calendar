use std::fs;
use std::path::Path;

use analyzer::Knowledge;

use crate::scenario_expect::{Expectation, Kind, NO_DOCUMENT, parse};
use crate::scenarios::Scenario;

pub(crate) const EXPECTATIONS: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/scenarios/expectations.json");
pub(crate) const SYNTHETIC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/synthetic/live-docs.json");
pub(crate) const SYNTHETIC_GAPS: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/synthetic/known-gaps.json");

fn synthetic() -> Result<(Vec<Scenario>, Vec<Expectation>), String> {
    let json = fs::read_to_string(SYNTHETIC).map_err(|error| format!("{SYNTHETIC}: {error}"))?;
    let gaps =
        fs::read_to_string(SYNTHETIC_GAPS).map_err(|error| format!("{SYNTHETIC_GAPS}: {error}"))?;
    crate::synthetic::parse(&json, &gaps)
}

fn load_expectations() -> Result<Vec<Expectation>, String> {
    let json =
        fs::read_to_string(EXPECTATIONS).map_err(|error| format!("{EXPECTATIONS}: {error}"))?;
    parse(&json)
}

fn first_duplicate<'a>(names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut seen = Vec::new();
    names.into_iter().find(|name| {
        let duplicate = seen.contains(name);
        seen.push(*name);
        duplicate
    })
}

fn validate(
    expectations: &[Expectation],
    source_kinds: &[(String, Kind)],
    documents: &[&str],
) -> Result<(), String> {
    if let Some(name) = first_duplicate(expectations.iter().map(|e| e.name.as_str())) {
        return Err(format!("{name}: 기대 이름이 중복됨"));
    }
    if let Some(name) = first_duplicate(source_kinds.iter().map(|(n, _)| n.as_str())) {
        return Err(format!("{name}: 시나리오 이름이 중복됨"));
    }
    for expect in expectations {
        let name = &expect.name;
        if expect.document != NO_DOCUMENT && !documents.contains(&expect.document.as_str()) {
            return Err(format!("{name}: 지식 문서가 없다: {}", expect.document));
        }
        let source = source_kinds
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, k)| *k);
        if let Some(actual) = source.filter(|kind| *kind != expect.kind) {
            return Err(format!(
                "{name}: 출처는 {}인데 {}으로 적혀 있다",
                actual.label(),
                expect.kind.label()
            ));
        }
    }
    Ok(())
}

pub(crate) fn load(knowledge: &Knowledge) -> Result<(Vec<Scenario>, Vec<Expectation>), String> {
    let (synthetic_scenarios, synthetic_expectations) = synthetic()?;
    let sources = [
        (Kind::Synthetic, crate::scenarios::all()),
        (
            Kind::Repro,
            crate::cases::load(Path::new(crate::cases::CASES_DIR))?,
        ),
        (Kind::Synthetic, synthetic_scenarios),
    ];
    let source_kinds: Vec<(String, Kind)> = sources
        .iter()
        .flat_map(|(kind, scenarios)| scenarios.iter().map(|s| (s.name.clone(), *kind)))
        .collect();
    let mut expectations = load_expectations()?;
    expectations.extend(synthetic_expectations);
    let documents: Vec<&str> = knowledge.incidents().iter().map(|k| k.source()).collect();
    validate(&expectations, &source_kinds, &documents)?;
    let scenarios = sources
        .into_iter()
        .flat_map(|(_, scenarios)| scenarios)
        .collect();
    Ok((scenarios, expectations))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retrieval::repository_knowledge;
    use crate::scenario_render::render;
    use crate::scenario_report::{evaluate, problems};

    fn expectations(json: &str) -> Vec<Expectation> {
        parse(json).unwrap()
    }

    #[test]
    fn an_expectation_needs_a_real_document_and_the_kind_of_its_source() {
        let kinds = [("a".to_owned(), Kind::Repro)];
        let documents = ["x.md"];
        let ok = expectations(r#"[{"name":"a","kind":"재현","document":"x.md"}]"#);
        let none = expectations(r#"[{"name":"a","kind":"재현","document":"none"}]"#);
        let typo = expectations(r#"[{"name":"a","kind":"재현","document":"y.md"}]"#);
        let wrong_kind = expectations(r#"[{"name":"a","kind":"합성","document":"x.md"}]"#);

        assert_eq!(validate(&ok, &kinds, &documents), Ok(()));
        assert_eq!(validate(&none, &kinds, &documents), Ok(()));
        let error = validate(&typo, &kinds, &documents).err().unwrap();
        assert!(error.contains("a: 지식 문서가 없다: y.md"), "{error}");
        let error = validate(&wrong_kind, &kinds, &documents).err().unwrap();
        assert!(
            error.contains("a: 출처는 재현인데 합성으로 적혀 있다"),
            "{error}"
        );
    }

    #[test]
    fn duplicate_names_across_expectation_files_or_scenario_sources_are_rejected() {
        let documents = ["x.md"];
        let mut twice = expectations(r#"[{"name":"a","kind":"합성","document":"none"}]"#);
        twice.extend(expectations(
            r#"[{"name":"a","kind":"합성","document":"x.md"}]"#,
        ));
        let once = expectations(r#"[{"name":"a","kind":"재현","document":"none"}]"#);
        let kinds = [("a".to_owned(), Kind::Repro)];
        let overlapping = [
            ("a".to_owned(), Kind::Repro),
            ("a".to_owned(), Kind::Synthetic),
        ];

        let error = validate(&twice, &[], &documents).err().unwrap();
        assert!(error.contains("a: 기대 이름이 중복됨"), "{error}");
        let error = validate(&once, &overlapping, &documents).err().unwrap();
        assert!(error.contains("a: 시나리오 이름이 중복됨"), "{error}");
        assert_eq!(validate(&once, &kinds, &documents), Ok(()));
    }

    #[test]
    fn every_scenario_matches_its_expectation_or_is_a_declared_known_gap() {
        let knowledge = repository_knowledge().unwrap();
        let (scenarios, expectations) = load(&knowledge).unwrap();
        let rows = evaluate(&scenarios, &expectations, &knowledge).unwrap();

        let found = problems(&rows);

        assert!(found.is_empty(), "{found:?}\n{}", render(&rows));
    }
}
