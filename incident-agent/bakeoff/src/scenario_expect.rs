use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum Kind {
    #[serde(rename = "재현")]
    Repro,
    #[serde(rename = "합성")]
    Synthetic,
    #[serde(rename = "운영")]
    Operation,
}

impl Kind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Repro => "재현",
            Self::Synthetic => "합성",
            Self::Operation => "운영",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BlameKind {
    Certain,
    Ambiguous,
    NotDeploy,
    Pending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SuspectKind {
    NewError,
    IncreasedError,
    NewWarning,
    IncreasedWarning,
    FirstChangedMetric,
    RelatedCommit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum NatureKind {
    Burst,
    Periodic,
    Unknown,
}

impl BlameKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Certain => "certain",
            Self::Ambiguous => "ambiguous",
            Self::NotDeploy => "not_deploy",
            Self::Pending => "pending",
        }
    }
}

impl SuspectKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::NewError => "new_error",
            Self::IncreasedError => "increased_error",
            Self::NewWarning => "new_warning",
            Self::IncreasedWarning => "increased_warning",
            Self::FirstChangedMetric => "first_changed_metric",
            Self::RelatedCommit => "related_commit",
        }
    }
}

impl NatureKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Burst => "burst",
            Self::Periodic => "periodic",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Expectation {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) document: String,
    #[serde(default)]
    pub(crate) model_called: Option<bool>,
    #[serde(default)]
    pub(crate) blame: Option<Vec<BlameKind>>,
    #[serde(default)]
    pub(crate) suspects_include: Vec<SuspectKind>,
    #[serde(default)]
    pub(crate) nature: Option<NatureKind>,
    #[serde(default)]
    pub(crate) known_gap: Option<String>,
    #[serde(default)]
    pub(crate) note: Option<String>,
}

pub(crate) const NO_DOCUMENT: &str = "none";

pub(crate) fn parse(json: &str) -> Result<Vec<Expectation>, String> {
    let expectations: Vec<Expectation> =
        serde_json::from_str(json).map_err(|error| error.to_string())?;
    let mut seen: Vec<&str> = Vec::new();
    for expectation in &expectations {
        let name = expectation.name.as_str();
        if seen.contains(&name) {
            return Err(format!("{name}: 이름이 중복됨"));
        }
        seen.push(name);
        if expectation.document != NO_DOCUMENT && !expectation.document.ends_with(".md") {
            return Err(format!(
                "{name}: document는 {NO_DOCUMENT} 또는 .md 파일 이름이어야 한다"
            ));
        }
        for (field, text) in [
            ("known_gap", &expectation.known_gap),
            ("note", &expectation.note),
        ] {
            if text.as_ref().is_some_and(|t| t.trim().is_empty()) {
                return Err(format!("{name}: {field}는 비어 있을 수 없다"));
            }
        }
        if expectation.blame.as_ref().is_some_and(Vec::is_empty) {
            return Err(format!("{name}: blame을 쓰려면 하나 이상 적어야 한다"));
        }
    }
    Ok(expectations)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_known_gap_or_note_text_is_rejected() {
        for field in ["known_gap", "note"] {
            let json = format!(r#"[{{"name":"a","kind":"합성","document":"none","{field}":" "}}]"#);

            let error = parse(&json).err().unwrap();

            assert!(error.contains(&format!("a: {field}")), "{error}");
        }
    }

    #[test]
    fn a_valid_file_parses_with_optional_items_left_out() {
        let json = r#"[
          {"name":"a","kind":"재현","document":"x.md","model_called":true,
           "blame":["certain","ambiguous"],"suspects_include":["first_changed_metric"],"nature":"burst",
           "known_gap":"문구가 달라 정확 일치 못 함","note":"기대를 고친 이유"},
          {"name":"b","kind":"합성","document":"none"}
        ]"#;

        let parsed = parse(json).unwrap();

        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].kind, Kind::Repro);
        assert_eq!(
            parsed[0].blame,
            Some(vec![BlameKind::Certain, BlameKind::Ambiguous])
        );
        assert_eq!(
            parsed[0].suspects_include,
            [SuspectKind::FirstChangedMetric]
        );
        assert_eq!(parsed[0].nature, Some(NatureKind::Burst));
        assert_eq!(
            parsed[0].known_gap.as_deref(),
            Some("문구가 달라 정확 일치 못 함")
        );
        assert_eq!(parsed[1].known_gap, None);
        assert_eq!(parsed[0].note.as_deref(), Some("기대를 고친 이유"));
        assert_eq!(parsed[1].note, None);
        assert_eq!(parsed[1].model_called, None);
        assert_eq!(parsed[1].blame, None);
        assert!(parsed[1].suspects_include.is_empty());
    }

    #[test]
    fn typos_duplicates_and_malformed_items_are_rejected_with_the_scenario_name() {
        for (json, keyword) in [
            (
                r#"[{"name":"a","kind":"재현","document":"x.md","modle_called":true}]"#,
                "modle_called",
            ),
            (r#"[{"name":"a","kind":"추측","document":"x.md"}]"#, "추측"),
            (r#"[{"name":"a","kind":"재현"}]"#, "document"),
            (r#"[{"name":"a","kind":"재현","document":"x.txt"}]"#, "a"),
            (
                r#"[{"name":"a","kind":"재현","document":"none","blame":[]}]"#,
                "a",
            ),
            (
                r#"[{"name":"a","kind":"재현","document":"none"},{"name":"a","kind":"합성","document":"none"}]"#,
                "a",
            ),
        ] {
            let error = parse(json).unwrap_err();
            assert!(error.contains(keyword), "{json}: {error}");
        }
    }
}
