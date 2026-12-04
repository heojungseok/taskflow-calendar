use crate::evidence_lines::truncate;
use crate::logline::{LogEntry, parse_error, parse_log, replace_quoted};
use crate::mask::{clean, mask_identifying, mask_log, mask_secrets};
use crate::stack::summarize;

pub(crate) struct Fingerprint {
    pub(crate) text: String,
    pub(crate) logger: String,
}

pub(crate) fn fingerprint(log_text: &str) -> Option<Fingerprint> {
    parse_error(log_text).map(|entry| build(&entry))
}

const MAX_SAMPLE_CHARS: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogPattern {
    pub fingerprint: String,
    pub sample: String,
}

pub fn log_pattern(log_text: &str) -> Option<LogPattern> {
    let fingerprint = fingerprint_any_level(log_text)?.text;
    Some(LogPattern {
        fingerprint,
        sample: truncate(&mask_log(&clean(log_text)), MAX_SAMPLE_CHARS),
    })
}

pub(crate) fn fingerprint_any_level(log_text: &str) -> Option<Fingerprint> {
    parse_log(log_text).map(|entry| build(&entry))
}

fn build(entry: &LogEntry<'_>) -> Fingerprint {
    let rest = cut_at(cut_at(entry.rest, " | "), " traceId=");
    let quoted = replace_quoted(rest, |_, _, _| "\"*\"".to_owned());
    let normalized = mask_secrets(&mask_ids(&mask_identifying(&quoted)));
    let stack = summarize(entry).map_or_else(String::new, |s| format!(" [{}]", s.exception()));
    Fingerprint {
        text: format!(
            "{} {} : {}{stack}",
            entry.level.as_str(),
            entry.logger,
            normalized.trim()
        ),
        logger: entry.logger.to_owned(),
    }
}

fn cut_at<'a>(text: &'a str, marker: &str) -> &'a str {
    text.split_once(marker).map_or(text, |(head, _)| head)
}

fn is_id_char(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, 'a'..='f' | '-')
}

fn mask_ids(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    for c in text.chars() {
        if is_id_char(c) {
            run.push(c);
            continue;
        }
        flush_run(&mut run, &mut out);
        out.push(c);
    }
    flush_run(&mut run, &mut out);
    out
}

fn flush_run(run: &mut String, out: &mut String) {
    if run.chars().any(|c| c.is_ascii_digit()) {
        out.push('#');
    } else {
        out.push_str(run);
    }
    run.clear();
}
