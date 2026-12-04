use std::collections::BTreeSet;

use crate::logline::{parse_error, request_trace_id};
use crate::model::{Evidence, Nature};

const MIN_ERRORS: usize = 3;
const MIN_DISTINCT: usize = 3;
const DOMINANT_NUMERATOR: usize = 4;
const DOMINANT_DENOMINATOR: usize = 5;
const MAX_INTERVAL_VARIATION: f64 = 0.2;

pub(crate) fn nature_of(evidence: &Evidence) -> Nature {
    let errors: Vec<(u64, Option<&str>)> = evidence
        .logs
        .iter()
        .filter(|line| parse_error(&line.text).is_some())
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
    if is_dominant(traced, total) && traces.len() >= MIN_DISTINCT {
        Nature::Burst
    } else if is_dominant(total - traced, total) && is_steady(&times) {
        Nature::Periodic
    } else {
        Nature::Unknown
    }
}

fn is_dominant(part: usize, total: usize) -> bool {
    part * DOMINANT_DENOMINATOR >= total * DOMINANT_NUMERATOR
}

fn is_steady(times: &BTreeSet<u64>) -> bool {
    if times.len() < MIN_DISTINCT {
        return false;
    }
    let ordered: Vec<u64> = times.iter().copied().collect();
    let gaps: Vec<f64> = ordered.windows(2).map(|w| (w[1] - w[0]) as f64).collect();
    let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
    let variance = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64;
    variance.sqrt() / mean <= MAX_INTERVAL_VARIATION
}
