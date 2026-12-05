use std::cmp::Reverse;

use crate::fingerprint::{Fingerprint, fingerprint};
use crate::increase::increased_error;
use crate::logline::request_trace_id;
use crate::model::{ErrorGroup, Evidence, LogLine, Missing, Suspect, Window};

const MAX_TRACE_IDS: usize = 3;

pub(crate) fn can_judge_new(evidence: &Evidence) -> bool {
    !evidence
        .missing
        .iter()
        .any(|gap| matches!(gap, Missing::Logs | Missing::Baseline))
}

pub(crate) fn error_suspects(evidence: &Evidence, window: &Window) -> Vec<Suspect> {
    let (seen, new): (Vec<ErrorGroup>, Vec<ErrorGroup>) =
        group_errors(&evidence.logs).into_iter().partition(|group| {
            evidence
                .patterns
                .iter()
                .any(|seen| seen.fingerprint == group.fingerprint)
        });
    new_error_suspect(&new)
        .into_iter()
        .chain(
            increased_error(seen, evidence, window)
                .map(|(group, count_7d)| Suspect::IncreasedError { group, count_7d }),
        )
        .collect()
}

fn new_error_suspect(groups: &[ErrorGroup]) -> Option<Suspect> {
    let first = first_seen(groups)?;
    let most_frequent = groups
        .iter()
        .max_by_key(|g| (g.count, Reverse(g.first_seen_unix)))
        .filter(|g| g.fingerprint != first.fingerprint);
    Some(Suspect::NewError {
        first: first.clone(),
        most_frequent: most_frequent.cloned(),
    })
}

pub(crate) fn first_seen(groups: &[ErrorGroup]) -> Option<&ErrorGroup> {
    groups
        .iter()
        .min_by_key(|g| (g.first_seen_unix, Reverse(g.count)))
}

fn group_errors(logs: &[LogLine]) -> Vec<ErrorGroup> {
    group_lines(logs.iter(), fingerprint)
}

pub(crate) fn group_lines<'a>(
    lines: impl Iterator<Item = &'a LogLine>,
    fingerprint: fn(&str) -> Option<Fingerprint>,
) -> Vec<ErrorGroup> {
    let mut groups: Vec<ErrorGroup> = Vec::new();
    for (text, logger, at_unix, trace_id) in fingerprints(lines, fingerprint) {
        match groups.iter_mut().find(|g| g.fingerprint == text) {
            Some(group) => {
                group.count += 1;
                group.first_seen_unix = group.first_seen_unix.min(at_unix);
                keep_trace_id(group, trace_id);
            }
            None => {
                let mut group = ErrorGroup {
                    fingerprint: text,
                    logger,
                    first_seen_unix: at_unix,
                    count: 1,
                    trace_ids: Vec::new(),
                };
                keep_trace_id(&mut group, trace_id);
                groups.push(group);
            }
        }
    }
    groups
}

fn fingerprints<'a>(
    lines: impl Iterator<Item = &'a LogLine>,
    fingerprint: fn(&str) -> Option<Fingerprint>,
) -> impl Iterator<Item = (String, String, u64, Option<String>)> {
    lines.filter_map(move |line| {
        let f = fingerprint(&line.text)?;
        Some((
            f.text,
            f.logger,
            line.at_unix,
            request_trace_id(&line.text).map(str::to_owned),
        ))
    })
}

fn keep_trace_id(group: &mut ErrorGroup, trace_id: Option<String>) {
    if let Some(id) = trace_id
        && group.trace_ids.len() < MAX_TRACE_IDS
        && !group.trace_ids.contains(&id)
    {
        group.trace_ids.push(id);
    }
}
