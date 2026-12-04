use crate::model::{ErrorGroup, Evidence, Requests, Suspect, Window};

const MIN_COUNT: usize = 5;
const MULTIPLE: f64 = 5.0;
const FLOOR_PER_HOUR: f64 = 0.1;
const HOURS_7D: f64 = 168.0;

pub(crate) fn increased_error(
    seen: Vec<ErrorGroup>,
    evidence: &Evidence,
    window: &Window,
) -> Option<Suspect> {
    let hours = window.to_unix.saturating_sub(window.from_unix).max(1) as f64 / 3600.0;
    seen.into_iter()
        .filter_map(|group| {
            let count_7d = evidence
                .patterns
                .iter()
                .find(|seen| seen.fingerprint == group.fingerprint)?
                .count_7d;
            grew(&group, count_7d, evidence.requests, hours).then_some((group, count_7d))
        })
        .max_by_key(|(group, _)| group.count)
        .map(|(group, count_7d)| Suspect::IncreasedError { group, count_7d })
}

fn grew(group: &ErrorGroup, count_7d: u64, requests: Option<Requests>, hours: f64) -> bool {
    if group.count < MIN_COUNT {
        return false;
    }
    let usual_per_hour = (count_7d as f64 / HOURS_7D).max(FLOOR_PER_HOUR);
    let count_multiple = group.count as f64 / hours / usual_per_hour;
    if count_multiple < MULTIPLE {
        return false;
    }
    if group.trace_ids.is_empty() {
        return true;
    }
    let Some(requests) = requests else {
        return false;
    };
    if requests.in_window == 0 || requests.per_hour_7d <= 0.0 {
        return true;
    }
    let request_multiple = requests.in_window as f64 / hours / requests.per_hour_7d;
    count_multiple / request_multiple >= MULTIPLE
}
