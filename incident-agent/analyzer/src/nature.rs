use std::collections::BTreeSet;

use crate::fingerprint::fingerprint;
use crate::logline::request_trace_id;
use crate::model::{Evidence, Nature, Suspect};

const MIN_ERRORS: usize = 3;
const MIN_TRACES: usize = 3;
const MIN_OCCURRENCES: usize = 3;
const DOMINANT_NUMERATOR: usize = 4;
const DOMINANT_DENOMINATOR: usize = 5;
const MAX_INTERVAL_VARIATION: f64 = 0.2;
const ROUND_SECS: u64 = 10;

pub(crate) fn nature_of(evidence: &Evidence, suspects: &[Suspect]) -> Nature {
    let picked = suspected_patterns(suspects);
    let errors: Vec<(u64, Option<&str>)> = evidence
        .logs
        .iter()
        .filter(|line| fingerprint(&line.text).is_some_and(|f| picked.contains(&f.text.as_str())))
        .map(|line| (line.at_unix, request_trace_id(&line.text)))
        .collect();
    let total = errors.len();
    if total < MIN_ERRORS {
        return Nature::Unknown;
    }
    let traces: BTreeSet<&str> = errors.iter().filter_map(|(_, trace)| *trace).collect();
    let traced = errors.iter().filter(|(_, trace)| trace.is_some()).count();
    let times: BTreeSet<u64> = errors
        .iter()
        .filter(|(_, trace)| trace.is_none())
        .map(|(at, _)| *at)
        .collect();
    if is_dominant(traced, total) && traces.len() >= MIN_TRACES {
        Nature::Burst
    } else if is_dominant(total - traced, total) && is_steady(&rounds(&times)) {
        Nature::Periodic
    } else {
        Nature::Unknown
    }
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
    if starts.len() < MIN_OCCURRENCES {
        return false;
    }
    let gaps: Vec<f64> = starts.windows(2).map(|w| (w[1] - w[0]) as f64).collect();
    let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
    let variance = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64;
    variance.sqrt() / mean <= MAX_INTERVAL_VARIATION
}
