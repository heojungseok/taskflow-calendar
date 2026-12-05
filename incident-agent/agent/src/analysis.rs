use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

use analyzer::{
    Alert, Blame, Clock, EvidenceSource, Knowledge, Model, Nature, Report, Suspect, triage,
};
use incident::Event;

use crate::journal::{self, DeployInfo};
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
    F: Fn(Option<DeployInfo>) -> S,
    S: EvidenceSource,
    M: Model,
    K: Clock,
{
    fn analyze(&self, (batch, alerts): Job) -> Event {
        let last_deploy = journal::last_deploy(&self.deploy_journal);
        let evidence = (self.evidence_for)(journal::deploy_info(&self.deploy_journal));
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
    let fingerprints = to_fix(reports);
    if fingerprints.is_empty() {
        return;
    }
    if let Some(patterns) = Patterns::open(patterns_path) {
        patterns.mark_to_fix(&fingerprints);
    }
}

fn to_fix(reports: &[Report]) -> Vec<&str> {
    reports
        .iter()
        .filter(|report| report.nature == Nature::Periodic || report.blame == Blame::NotDeploy)
        .flat_map(|report| &report.suspects)
        .flat_map(|suspect| match suspect {
            Suspect::NewError {
                first,
                most_frequent,
            } => [Some(first), most_frequent.as_ref()],
            Suspect::IncreasedError { group, .. }
            | Suspect::NewWarning { group }
            | Suspect::IncreasedWarning { group, .. } => [Some(group), None],
            _ => [None, None],
        })
        .flatten()
        .map(|group| group.fingerprint.as_str())
        .collect()
}

pub(crate) fn run<F, S, M, K>(
    analyst: &Analyst<F, M, K>,
    jobs: Receiver<Job>,
    events: Sender<Event>,
) where
    F: Fn(Option<DeployInfo>) -> S,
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

#[cfg(test)]
mod tests {
    use analyzer::{Blame, ErrorGroup, Nature, Suspect};

    use super::*;
    use crate::test_support::{T0, alert, report};

    fn judged(nature: Nature, blame: Blame) -> Report {
        let mut report = report(&[alert("backend", T0)], true);
        report.nature = nature;
        report.blame = blame;
        report.suspects = vec![Suspect::NewError {
            first: ErrorGroup {
                fingerprint: "ERROR c.t.p.TaskSearchService : NullPointerException".to_owned(),
                logger: "c.t.p.TaskSearchService".to_owned(),
                first_seen_unix: T0,
                count: 3,
                trace_ids: Vec::new(),
            },
            most_frequent: None,
        }];
        report
    }

    #[test]
    fn i1_주기형이거나_배포_탓이_아닌_사건의_근거만_고칠_거리다() {
        let cases = [
            (Nature::Periodic, Blame::Certain, true),
            (Nature::Burst, Blame::NotDeploy, true),
            (Nature::Burst, Blame::Certain, false),
            (Nature::Burst, Blame::Ambiguous { unmet: Vec::new() }, false),
            (
                Nature::Burst,
                Blame::Pending {
                    unmet: Vec::new(),
                    deploy_sha: String::new(),
                },
                false,
            ),
        ];
        for (nature, blame, expected) in cases {
            let reports = [judged(nature, blame.clone())];
            assert_eq!(
                !to_fix(&reports).is_empty(),
                expected,
                "{nature:?} {blame:?}"
            );
        }
    }
}
