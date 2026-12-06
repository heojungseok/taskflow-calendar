use analyzer::KnowledgeOrigin;

use crate::Sources;
use crate::text::{BANNER, bounded, clean};

const MAX_INPUT_CHARS: usize = 2_000;
const FIELD_CHARS: usize = 400;

pub(crate) fn search_knowledge(sources: &Sources, log_line: &str) -> Result<String, String> {
    let line = log_line.trim();
    let length = line.chars().count();
    if length == 0 || length > MAX_INPUT_CHARS {
        return Err(format!("log_line은 1~{MAX_INPUT_CHARS}자여야 한다"));
    }
    let Some(known) = sources.knowledge.lookup(line) else {
        return Ok(format!("{BANNER}\n일치하는 지식 문서가 없다"));
    };
    let origin = match known.origin() {
        KnowledgeOrigin::Operation => "운영",
        KnowledgeOrigin::Repro => "재현",
    };
    let visitor = if known.visitor_triggerable() {
        "가능"
    } else {
        "불가"
    };
    Ok(bounded(format!(
        "{BANNER}\n문서: {}\n문서 근거: {origin}\n방문자 유발: {visitor}\n조치(인용): {}",
        clean(known.source(), FIELD_CHARS),
        clean(known.action(), FIELD_CHARS)
    )))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::fixtures::sources;
    use crate::text::BANNER;

    fn with_repository_knowledge(name: &str) -> Sources {
        let mut sources = sources(name);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../knowledge");
        let (knowledge, issues) = analyzer::load_knowledge(&dir);
        assert!(issues.is_empty(), "{issues:?}");
        sources.knowledge = knowledge;
        sources
    }

    #[test]
    fn a_matching_error_line_returns_the_document_origin_and_the_quoted_action() {
        let sources = with_repository_knowledge("search");

        let text = search_knowledge(
            &sources,
            "ERROR c.t.c.worker.CalendarOutboxWorker : [Worker] Token refresh failed for Outbox 12: x",
        )
        .unwrap();

        assert_eq!(text.lines().next(), Some(BANNER));
        for expected in [
            "문서: outbox-token-refresh-failed.md",
            "문서 근거: 운영",
            "방문자 유발: 가능",
            "조치(인용): 이미 FAILED가 된 Outbox는",
        ] {
            assert!(text.contains(expected), "{expected}\n{text}");
        }
    }

    #[test]
    fn other_lines_say_no_document_matched_and_the_input_is_bounded() {
        let sources = with_repository_knowledge("search-none");

        let none = search_knowledge(&sources, "ERROR c.t.Other : something else entirely").unwrap();
        let empty = search_knowledge(&sources, "  ").unwrap_err();
        let long = search_knowledge(&sources, &"가".repeat(2_001)).unwrap_err();

        assert!(none.contains("일치하는 지식 문서가 없다"), "{none}");
        assert!(empty.contains("1~2000자"), "{empty}");
        assert!(long.contains("1~2000자"), "{long}");
    }
}
