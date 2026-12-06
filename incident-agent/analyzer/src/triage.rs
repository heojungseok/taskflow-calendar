use std::collections::BTreeSet;

use crate::analysis::analyze;
use crate::blame::blame_of;
use crate::commit::related_commit;
use crate::grouping::group_alerts;
use crate::known::match_known;
use crate::metric::first_changed_metric;
use crate::model::{
    Alert, Analysis, Blame, Evidence, Knowledge, KnownMatch, Missing, Report, Service, SkipReason,
    Suspect, Trail, Window,
};
use crate::nature::nature_of;
use crate::new_error::{can_judge_new, error_suspects};
use crate::ports::{Clock, EvidenceSource, Model};
use crate::prompt::{self, Prompt};
use crate::warn_suspects::{is_degraded, warn_suspects};

const LOOKBACK_SECS: u64 = 900;

const MAX_MODEL_CALLS: usize = 3;

pub fn triage(
    alerts: &[Alert],
    knowledge: &Knowledge,
    evidence: &impl EvidenceSource,
    clock: &impl Clock,
    model: &impl Model,
) -> Vec<Report> {
    let mut calls = 0;
    group_alerts(alerts)
        .into_iter()
        .map(|incident| report_for(incident, knowledge, evidence, clock, (model, &mut calls)))
        .collect()
}

fn report_for(
    alerts: Vec<Alert>,
    knowledge: &Knowledge,
    source: &impl EvidenceSource,
    clock: &impl Clock,
    (model, calls): (&impl Model, &mut usize),
) -> Report {
    let (collected, window) = collect_evidence(&alerts, source, clock);
    let known_incident = match_known(knowledge, &collected);
    let suspects = suspects_for(&collected, &window, &alerts);
    let degraded = is_degraded(&alerts, &suspects);
    let nature = nature_of(&collected, &suspects);
    let blame = blame_of(&collected, &suspects, nature);
    let (analysis, summary, sent_lines) = if known_incident
        .as_ref()
        .is_some_and(KnownMatch::answers_without_model)
    {
        (Analysis::Skipped(SkipReason::KnownIncident), None, 0)
    } else {
        let prompt = prompt::build(&alerts, &collected, &suspects, &blame);
        analysis_for(model, &prompt, calls)
    };
    let deploy_summary = summary.filter(|_| matches!(blame, Blame::Ambiguous { .. }));
    Report {
        trail: Trail {
            window,
            log_lines: collected.logs.len(),
            sent_lines,
        },
        analysis,
        deploy_summary,
        known_incident,
        blame,
        degraded,
        nature,
        suspects,
        missing: collected.missing,
        alerts,
    }
}

fn analysis_for(
    model: &impl Model,
    prompt: &Prompt,
    calls: &mut usize,
) -> (Analysis, Option<String>, usize) {
    if prompt.lines.is_empty() {
        return (Analysis::Skipped(SkipReason::NoEvidence), None, 0);
    }
    if *calls >= MAX_MODEL_CALLS {
        return (Analysis::Skipped(SkipReason::CallLimit), None, 0);
    }
    *calls += 1;
    let (analysis, summary) = analyze(model, prompt);
    (analysis, summary, prompt.lines.len())
}

fn collect_evidence(
    alerts: &[Alert],
    source: &impl EvidenceSource,
    clock: &impl Clock,
) -> (Evidence, Window) {
    let first = alerts.first().map_or(0, |alert| alert.starts_at_unix);
    let last = alerts.last().map_or(0, |alert| alert.starts_at_unix);
    let window = Window {
        from_unix: first.saturating_sub(LOOKBACK_SECS),
        to_unix: clock.now_unix().max(last),
    };
    let services: Vec<Service> = alerts
        .iter()
        .map(|alert| alert.service.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let evidence = source
        .collect(&window, &services)
        .unwrap_or_else(|_| Evidence {
            missing: vec![Missing::Evidence],
            ..Evidence::default()
        });
    (evidence, window)
}

fn suspects_for(evidence: &Evidence, window: &Window, alerts: &[Alert]) -> Vec<Suspect> {
    let (errors, warnings) = if can_judge_new(evidence) {
        (
            error_suspects(evidence, window),
            warn_suspects(alerts, evidence, window),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let commit = errors
        .iter()
        .find_map(|suspect| related_commit(evidence, suspect));
    errors
        .into_iter()
        .chain(warnings)
        .chain(first_changed_metric(evidence))
        .chain(commit)
        .collect()
}
