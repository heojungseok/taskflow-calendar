use std::path::PathBuf;

use mcp::Sources;

fn required(lookup: &impl Fn(&str) -> Option<String>, key: &str) -> Result<PathBuf, String> {
    lookup(key)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| format!("{key}가 필요하다"))
}

pub(crate) fn sources(lookup: impl Fn(&str) -> Option<String>) -> Result<Sources, String> {
    let db_path = required(&lookup, "AGENT_DB_PATH")?;
    let knowledge_dir = required(&lookup, "AGENT_KNOWLEDGE_DIR")?;
    let drafts_dir = required(&lookup, "AGENT_DRAFTS_DIR")?;
    let journal_path = required(&lookup, "AGENT_DEPLOY_JOURNAL")?;
    let (knowledge, issues) = analyzer::load_knowledge(&knowledge_dir);
    for issue in issues {
        eprintln!("knowledge {} {:?}", issue.file, issue.kind);
    }
    Ok(Sources {
        db_path,
        knowledge,
        drafts_dir,
        journal_path,
    })
}

pub(crate) fn run() -> Result<(), String> {
    mcp::serve_stdio(sources(|key| std::env::var(key).ok())?)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn lookup(vars: &[(&'static str, String)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<&str, String> = vars.iter().cloned().collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn builds_the_sources_from_the_four_read_paths() {
        let knowledge = tempfile::tempdir().unwrap();
        let vars = [
            ("AGENT_DB_PATH", "/data/agent.sqlite3".to_owned()),
            (
                "AGENT_KNOWLEDGE_DIR",
                knowledge.path().display().to_string(),
            ),
            ("AGENT_DRAFTS_DIR", "/incident/drafts".to_owned()),
            (
                "AGENT_DEPLOY_JOURNAL",
                "/deploy-state/journal.tsv".to_owned(),
            ),
        ];

        let sources = sources(lookup(&vars)).unwrap();

        assert_eq!(sources.db_path.to_str(), Some("/data/agent.sqlite3"));
        assert_eq!(sources.drafts_dir.to_str(), Some("/incident/drafts"));
        assert_eq!(
            sources.journal_path.to_str(),
            Some("/deploy-state/journal.tsv")
        );
        assert!(sources.knowledge.incidents().is_empty());
    }

    #[test]
    fn reads_exactly_four_environment_keys_and_never_a_secret() {
        let asked = std::cell::RefCell::new(Vec::<String>::new());
        let record = |key: &str| {
            asked.borrow_mut().push(key.to_owned());
            Some("/x".to_owned())
        };

        sources(record).unwrap();

        let mut keys = asked.into_inner();
        keys.sort();
        assert_eq!(
            keys,
            [
                "AGENT_DB_PATH",
                "AGENT_DEPLOY_JOURNAL",
                "AGENT_DRAFTS_DIR",
                "AGENT_KNOWLEDGE_DIR"
            ]
        );
    }

    #[test]
    fn names_the_missing_variable() {
        let error = sources(lookup(&[("AGENT_DB_PATH", "/x".to_owned())]))
            .err()
            .unwrap();

        assert!(error.contains("AGENT_KNOWLEDGE_DIR"), "{error}");
    }
}
