use std::collections::HashMap;

use analyzer::{Evidence, LogLine, Service};
use serde::Deserialize;

use crate::scenario_expect::{Expectation, Kind, NO_DOCUMENT};
use crate::scenarios::Scenario;
use crate::score::Expect;

const ALERT: &str = "backend error logs";
const ALERT_AT: u64 = 1_000;
const NOW: u64 = 1_100;
const FIRST_LOG_AT: u64 = 1_050;

const LABELS: [(&str, &str, bool); 4] = [
    ("outbox_refresh", "outbox-token-refresh-failed.md", true),
    ("demo_cleanup", "demo-cleanup-failed.md", false),
    (
        "google_exchange",
        "google-oauth-token-exchange-failed.md",
        true,
    ),
    (
        "embedding_schema",
        "task-search-embedding-schema-missing.md",
        false,
    ),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    positive_for: String,
    logs: Vec<String>,
    why: String,
}

struct Gaps(HashMap<String, String>);

impl<'de> Deserialize<'de> for Gaps {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Pairs;
        impl<'de> serde::de::Visitor<'de> for Pairs {
            type Value = Gaps;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("사례 id를 키로 하는 객체")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Gaps, A::Error> {
                let mut gaps = HashMap::new();
                while let Some((id, reason)) = map.next_entry::<String, String>()? {
                    if gaps.contains_key(&id) {
                        return Err(serde::de::Error::custom(format!(
                            "{id}: 알려진 한계가 중복됨"
                        )));
                    }
                    gaps.insert(id, reason);
                }
                Ok(Gaps(gaps))
            }
        }
        deserializer.deserialize_map(Pairs)
    }
}

pub(crate) fn parse(
    json: &str,
    gaps_json: &str,
) -> Result<(Vec<Scenario>, Vec<Expectation>), String> {
    let entries: Vec<Entry> = serde_json::from_str(json).map_err(|error| error.to_string())?;
    let gaps = serde_json::from_str::<Gaps>(gaps_json)
        .map_err(|error| error.to_string())?
        .0;
    if let Some(unknown) = gaps.keys().find(|id| !entries.iter().any(|e| &e.id == *id)) {
        return Err(format!("{unknown}: 알려진 한계가 가리키는 사례가 없다"));
    }
    let mut scenarios = Vec::new();
    let mut expectations = Vec::new();
    for entry in entries {
        if scenarios.iter().any(|s: &Scenario| s.name == entry.id) {
            return Err(format!("{}: id가 중복됨", entry.id));
        }
        if entry.logs.is_empty()
            || entry
                .logs
                .iter()
                .any(|line| line.trim().is_empty() || line.contains('\n'))
        {
            return Err(format!(
                "{}: logs는 한 줄짜리 비어 있지 않은 줄이어야 한다",
                entry.id
            ));
        }
        if entry.why.trim().is_empty() {
            return Err(format!("{}: why는 비어 있을 수 없다", entry.id));
        }
        if gaps.get(&entry.id).is_some_and(|gap| gap.trim().is_empty()) {
            return Err(format!(
                "{}: 알려진 한계 사유는 비어 있을 수 없다",
                entry.id
            ));
        }
        let (document, model_called) = label(&entry)?;
        expectations.push(Expectation {
            name: entry.id.clone(),
            kind: Kind::Synthetic,
            document,
            model_called,
            blame: None,
            suspects_include: Vec::new(),
            nature: None,
            known_gap: gaps.get(&entry.id).cloned(),
            note: None,
        });
        scenarios.push(scenario(entry));
    }
    Ok((scenarios, expectations))
}

fn label(entry: &Entry) -> Result<(String, Option<bool>), String> {
    if entry.positive_for == "none" {
        return Ok((NO_DOCUMENT.to_owned(), None));
    }
    LABELS
        .iter()
        .find(|(id, _, _)| *id == entry.positive_for)
        .map(|(_, document, model_called)| ((*document).to_owned(), Some(*model_called)))
        .ok_or_else(|| format!("{}: 알 수 없는 라벨 {}", entry.id, entry.positive_for))
}

fn scenario(entry: Entry) -> Scenario {
    let logs = entry
        .logs
        .into_iter()
        .zip(FIRST_LOG_AT..)
        .map(|(text, at_unix)| LogLine {
            service: Service::new("backend"),
            at_unix,
            text,
        })
        .collect();
    Scenario {
        name: entry.id,
        alert: ALERT.to_owned(),
        alert_at: ALERT_AT,
        service: Service::new("backend"),
        now: NOW,
        evidence: Evidence {
            logs,
            ..Evidence::default()
        },
        expect: Expect::Unknown,
        suspect: None,
        known_gap: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario_expect::Kind;

    const SAMPLE: &str = r#"[
      {"id":"outbox-pos","positive_for":"outbox_refresh",
       "logs":["ERROR scheduling-1/c.t.c.worker.CalendarOutboxWorker : [Worker] Token refresh failed for Outbox 7: x"],
       "why":"w"},
      {"id":"cleanup-pos","positive_for":"demo_cleanup",
       "logs":["ERROR scheduling-1/c.taskflow.demo.DemoCleanupScheduler : Demo cleanup failed. errorType=QueryTimeoutException"],
       "why":"w"},
      {"id":"neg","positive_for":"none",
       "logs":["WARN  main/c.t.Other : something", "ERROR main/c.t.Other : else"],"why":"w"}
    ]"#;

    #[test]
    fn labels_become_scenarios_with_the_expected_document_and_model_use() {
        let (scenarios, expectations) = parse(SAMPLE, "{}").unwrap();

        assert_eq!(scenarios.len(), 3);
        assert_eq!(scenarios[2].evidence.logs.len(), 2);
        assert_eq!(scenarios[0].evidence.logs[0].service.as_str(), "backend");
        let by = |name: &str| expectations.iter().find(|e| e.name == name).unwrap();
        assert_eq!(by("outbox-pos").document, "outbox-token-refresh-failed.md");
        assert_eq!(by("outbox-pos").model_called, Some(true));
        assert_eq!(by("cleanup-pos").document, "demo-cleanup-failed.md");
        assert_eq!(by("cleanup-pos").model_called, Some(false));
        assert_eq!(by("neg").document, "none");
        assert_eq!(by("neg").model_called, None);
        assert!(expectations.iter().all(|e| e.kind == Kind::Synthetic));
    }

    #[test]
    fn unknown_labels_duplicate_ids_and_multiline_logs_are_rejected_with_the_id() {
        for (json, keyword) in [
            (
                r#"[{"id":"a","positive_for":"nope","logs":["x"],"why":"w"}]"#,
                "a",
            ),
            (
                r#"[{"id":"a","positive_for":"none","logs":[],"why":"w"}]"#,
                "a",
            ),
            (
                r#"[{"id":"a","positive_for":"none","logs":["x\ny"],"why":"w"}]"#,
                "a",
            ),
            (
                r#"[{"id":"a","positive_for":"none","logs":["x"],"why":"w"},{"id":"a","positive_for":"none","logs":["y"],"why":"w"}]"#,
                "a",
            ),
            (
                r#"[{"id":"a","positive_for":"none","logs":["x"],"why":"w","extra":1}]"#,
                "extra",
            ),
            (
                r#"[{"id":"a","positive_for":"none","logs":["x"],"why":" "}]"#,
                "a: why",
            ),
        ] {
            let error = parse(json, "{}").err().unwrap();
            assert!(error.contains(keyword), "{json}: {error}");
        }
    }

    #[test]
    fn declared_gaps_are_attached_to_their_ids_and_unknown_ids_are_rejected() {
        let (_, expectations) = parse(SAMPLE, r#"{"neg": "초안 문서가 걸린다"}"#).unwrap();

        let neg = expectations.iter().find(|e| e.name == "neg").unwrap();
        assert_eq!(neg.known_gap.as_deref(), Some("초안 문서가 걸린다"));
        assert!(
            expectations
                .iter()
                .filter(|e| e.known_gap.is_some())
                .count()
                == 1
        );

        let error = parse(SAMPLE, r#"{"nope": "x"}"#).err().unwrap();
        assert!(error.contains("nope"), "{error}");
        let duplicate = parse(SAMPLE, r#"{"neg": "a", "neg": "b"}"#).err().unwrap();
        assert!(
            duplicate.contains("neg: 알려진 한계가 중복됨"),
            "{duplicate}"
        );
        let blank = parse(SAMPLE, r#"{"neg": " "}"#).err().unwrap();
        assert!(blank.contains("neg: 알려진 한계"), "{blank}");
    }
}
