use std::path::PathBuf;
use std::time::Duration;

use analyzer::{
    Commit, Evidence, EvidenceError, EvidenceSource, LogLine, MetricSeries, Missing, Requests,
    SeenPattern, Service, Window,
};
use incident::Deploy;

use crate::http::Http;
use crate::loki;
use crate::metrics::METRICS;
use crate::patterns::Patterns;
use crate::{github, prometheus};

const HTTP_TIMEOUT: Duration = Duration::from_secs(10);
const WEEK_SECS: u64 = 7 * 24 * 3600;
const WEEK_HOURS: f64 = 168.0;

#[derive(Clone)]
pub(crate) struct Github {
    pub(crate) api_base: String,
    pub(crate) repo: String,
}

#[derive(Clone)]
pub(crate) struct Sources {
    loki_url: String,
    prometheus_url: String,
    github: Option<Github>,
    patterns_path: PathBuf,
    http: Http,
}

pub(crate) struct ForBatch {
    sources: Sources,
    deploy: Option<Deploy>,
}

impl Sources {
    pub(crate) fn new(
        loki_url: String,
        prometheus_url: String,
        github: Option<Github>,
        patterns_path: PathBuf,
    ) -> Self {
        Self {
            loki_url,
            prometheus_url,
            github,
            patterns_path,
            http: Http::new(HTTP_TIMEOUT),
        }
    }

    pub(crate) fn fill_patterns(&self, now_unix: u64) {
        if let Some(mut patterns) = Patterns::open(&self.patterns_path) {
            let batch = self.for_batch(None);
            patterns.sync(|span| batch.backend_logs(span), now_unix, None);
        }
    }

    pub(crate) fn for_batch(&self, deploy: Option<Deploy>) -> ForBatch {
        ForBatch {
            sources: self.clone(),
            deploy,
        }
    }
}

struct Metrics {
    series: Vec<MetricSeries>,
    unreachable: bool,
}

impl ForBatch {
    fn metrics(&self, window: &Window) -> Metrics {
        let sources = &self.sources;
        let span = (window.from_unix, window.to_unix);
        let mut series = Vec::new();
        let mut answered = false;
        let mut first_failure = None;
        for spec in &METRICS {
            match prometheus::fetch(&sources.http, &sources.prometheus_url, spec, span) {
                Ok(found) => {
                    answered = true;
                    series.extend(found);
                }
                Err(failure) => first_failure = first_failure.or(Some(failure)),
            }
        }
        if let Some(failure) = first_failure {
            crate::syslog::line(&format!("evidence prometheus failed: {failure}"));
        }
        Metrics {
            series,
            unreachable: !answered,
        }
    }

    fn commits(&self) -> Vec<Commit> {
        let (Some(github), Some(deploy)) = (&self.sources.github, &self.deploy) else {
            return Vec::new();
        };
        match github::changed_files(&self.sources.http, github, deploy) {
            Ok(commit) => vec![commit],
            Err(failure) => {
                crate::syslog::line(&format!("evidence github failed: {failure}"));
                Vec::new()
            }
        }
    }

    fn history(&self, from_unix: u64, to_unix: u64) -> Option<Vec<SeenPattern>> {
        let mut patterns = Patterns::open(&self.sources.patterns_path)?;
        let synced = patterns.sync(
            |span| self.backend_logs(span),
            to_unix,
            self.deploy.as_ref(),
        );
        synced.then(|| patterns.seen_before(from_unix)).flatten()
    }

    fn backend_logs(&self, span: (u64, u64)) -> Option<Vec<LogLine>> {
        self.logs(&[Service::new("backend")], span, "patterns")
    }

    fn requests(&self, window: &Window) -> Option<Requests> {
        let sources = &self.sources;
        let count = |at, secs| loki::count_requests(&sources.http, &sources.loki_url, at, secs);
        let span = window.to_unix.saturating_sub(window.from_unix);
        match (
            count(window.to_unix, span),
            count(window.from_unix, WEEK_SECS),
        ) {
            (Ok(in_window), Ok(week)) => Some(Requests {
                in_window,
                per_hour_7d: week as f64 / WEEK_HOURS,
            }),
            (Err(failure), _) | (_, Err(failure)) => {
                crate::syslog::line(&format!("evidence loki requests failed: {failure}"));
                None
            }
        }
    }

    fn logs(&self, services: &[Service], span: (u64, u64), what: &str) -> Option<Vec<LogLine>> {
        let sources = &self.sources;
        match loki::fetch(&sources.http, &sources.loki_url, services, span) {
            Ok(lines) => Some(lines),
            Err(failure) => {
                crate::syslog::line(&format!("evidence loki {what} failed: {failure}"));
                None
            }
        }
    }
}

impl EvidenceSource for ForBatch {
    fn collect(&self, window: &Window, services: &[Service]) -> Result<Evidence, EvidenceError> {
        let span = (window.from_unix, window.to_unix);
        let logs = self.logs(services, span, "logs");
        let history = self.history(window.from_unix, window.to_unix);
        let metrics = self.metrics(window);
        if logs.is_none() && metrics.unreachable {
            return Err(EvidenceError::Other(
                "loki and prometheus failed".to_owned(),
            ));
        }
        let mut missing = Vec::new();
        if logs.is_none() {
            missing.push(Missing::Logs);
        }
        if history.is_none() {
            missing.push(Missing::Baseline);
        }
        Ok(Evidence {
            logs: logs.unwrap_or_default(),
            patterns: history.unwrap_or_default(),
            requests: self.requests(window),
            commits: self.commits(),
            metrics: metrics.series,
            missing,
        })
    }
}

#[cfg(test)]
mod tests;
