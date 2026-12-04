use std::collections::BTreeSet;

use crate::fingerprint::fingerprint;
use crate::logline::{parse_error, request_trace_id};
use crate::model::{Evidence, Nature, Suspect};

const MIN_ERRORS: usize = 3;
const MIN_TRACES: usize = 3;
const MIN_OCCURRENCES: usize = 3;
const DOMINANT_NUMERATOR: usize = 4;
const DOMINANT_DENOMINATOR: usize = 5;
const MAX_INTERVAL_VARIATION: f64 = 0.2;
const ROUND_SECS: u64 = 10;
const SCHEDULER_PREFIXES: [&str; 2] = ["scheduling-", "outbox-worker"];

struct Occurrence<'a> {
    at_unix: u64,
    trace: Option<&'a str>,
    scheduled: bool,
}

pub(crate) fn nature_of(evidence: &Evidence, suspects: &[Suspect]) -> Nature {
    let picked = suspected_patterns(suspects);
    let errors: Vec<Occurrence<'_>> = evidence
        .logs
        .iter()
        .filter(|line| fingerprint(&line.text).is_some_and(|f| picked.contains(&f.text.as_str())))
        .map(|line| Occurrence {
            at_unix: line.at_unix,
            trace: request_trace_id(&line.text),
            scheduled: from_scheduler(&line.text),
        })
        .collect();
    let total = errors.len();
    if total < MIN_ERRORS {
        return Nature::Unknown;
    }
    let traces: BTreeSet<&str> = errors.iter().filter_map(|e| e.trace).collect();
    let untraced: Vec<&Occurrence<'_>> = errors.iter().filter(|e| e.trace.is_none()).collect();
    let starts = rounds(&untraced.iter().map(|e| e.at_unix).collect());
    let scheduled = untraced.iter().all(|e| e.scheduled);
    if is_dominant(total - untraced.len(), total) && traces.len() >= MIN_TRACES {
        Nature::Burst
    } else if is_dominant(untraced.len(), total)
        && starts.len() >= MIN_OCCURRENCES
        && (scheduled || is_steady(&starts))
    {
        Nature::Periodic
    } else {
        Nature::Unknown
    }
}

fn from_scheduler(text: &str) -> bool {
    parse_error(text)
        .and_then(|entry| entry.thread)
        .is_some_and(|thread| SCHEDULER_PREFIXES.iter().any(|p| thread.starts_with(p)))
}

fn suspected_patterns(suspects: &[Suspect]) -> Vec<&str> {
    suspects
        .iter()
        .flat_map(|suspect| match suspect {
            Suspect::NewError {
                first,
                most_frequent,
            } => [Some(first), most_frequent.as_ref()],
            Suspect::IncreasedError { group, .. } => [Some(group), None],
            _ => [None, None],
        })
        .flatten()
        .map(|group| group.fingerprint.as_str())
        .collect()
}

fn is_dominant(part: usize, total: usize) -> bool {
    part * DOMINANT_DENOMINATOR >= total * DOMINANT_NUMERATOR
}

fn rounds(times: &BTreeSet<u64>) -> Vec<u64> {
    let mut starts: Vec<u64> = Vec::new();
    let mut last = None;
    for &at in times {
        if last.is_none_or(|previous| at - previous > ROUND_SECS) {
            starts.push(at);
        }
        last = Some(at);
    }
    starts
}

fn is_steady(starts: &[u64]) -> bool {
    let gaps: Vec<f64> = starts.windows(2).map(|w| (w[1] - w[0]) as f64).collect();
    let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
    let variance = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64;
    variance.sqrt() / mean <= MAX_INTERVAL_VARIATION
}
