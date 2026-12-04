use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

use analyzer::{Alert, Clock, EvidenceSource, Knowledge, Model, Report, Suspect, triage};
use incident::{Deploy, Event};

use crate::journal;
use crate::patterns::Patterns;

pub(crate) type Job = (u64, Vec<Alert>);

pub(crate) struct Analyst<F, M, K> {
    pub(crate) knowledge: Knowledge,
    pub(crate) evidence_for: F,
    pub(crate) model: M,
    pub(crate) clock: K,
    pub(crate) deploy_journal: PathBuf,
    pub(crate) patterns_path: PathBuf,
}

impl<F, S, M, K> Analyst<F, M, K>
where
    F: Fn(Option<Deploy>) -> S,
    S: EvidenceSource,
    M: Model,
    K: Clock,
{
    fn analyze(&self, (batch, alerts): Job) -> Event {
        let last_deploy = journal::last_deploy(&self.deploy_journal);
        let evidence = (self.evidence_for)(last_deploy.clone());
        let reports = triage(
            &alerts,
            &self.knowledge,
            &evidence,
            &self.clock,
            &self.model,
        );
        mark_to_fix(&self.patterns_path, &reports);
        Event::Analyzed {
            batch,
            reports,
            last_deploy,
        }
    }
}

fn mark_to_fix(patterns_path: &Path, reports: &[Report]) {
    let fingerprints: Vec<&str> = reports
        .iter()
        .flat_map(|report| &report.suspects)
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
        .collect();
    if fingerprints.is_empty() {
        return;
    }
    if let Some(patterns) = Patterns::open(patterns_path) {
        patterns.mark_to_fix(&fingerprints);
    }
}

pub(crate) fn run<F, S, M, K>(
    analyst: &Analyst<F, M, K>,
    jobs: Receiver<Job>,
    events: Sender<Event>,
) where
    F: Fn(Option<Deploy>) -> S,
    S: EvidenceSource,
    M: Model,
    K: Clock,
{
    while let Ok(job) = jobs.recv() {
        if events.send(analyst.analyze(job)).is_err() {
            break;
        }
    }
}
