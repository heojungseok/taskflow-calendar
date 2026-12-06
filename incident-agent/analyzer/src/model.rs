#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Service(String);

impl Service {
    pub fn new(name: &str) -> Self {
        Self(name.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub name: String,
    pub service: Service,
    pub starts_at_unix: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub from_unix: u64,
    pub to_unix: u64,
}

pub use crate::deploy_model::{Blame, Condition, DeployFacts};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Evidence {
    pub logs: Vec<LogLine>,
    pub patterns: Vec<SeenPattern>,
    pub requests: Option<Requests>,
    pub commits: Vec<Commit>,
    pub metrics: Vec<MetricSeries>,
    pub missing: Vec<Missing>,
    pub deploy: Option<DeployFacts>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenPattern {
    pub fingerprint: String,
    pub count_7d: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Requests {
    pub in_window: u64,
    pub per_hour_7d: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Knowledge {
    incidents: Vec<KnownIncident>,
}

impl Knowledge {
    pub(crate) fn from_verified(incidents: Vec<KnownIncident>) -> Self {
        Self { incidents }
    }

    pub fn incidents(&self) -> &[KnownIncident] {
        &self.incidents
    }

    pub fn lookup(&self, log_line: &str) -> Option<&KnownIncident> {
        let fingerprint = crate::fingerprint::fingerprint(log_line)?;
        self.incidents
            .iter()
            .find(|known| crate::known::signature_matches(known, &fingerprint.text))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trail {
    pub window: Window,
    pub log_lines: usize,
    pub sent_lines: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub alerts: Vec<Alert>,
    pub trail: Trail,
    pub known_incident: Option<KnownMatch>,
    pub suspects: Vec<Suspect>,
    pub missing: Vec<Missing>,
    pub analysis: Analysis,
    pub nature: Nature,
    pub blame: Blame,
    pub degraded: bool,
    pub deploy_summary: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nature {
    Burst,
    Periodic,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub service: Service,
    pub at_unix: u64,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeOrigin {
    Repro,
    Operation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownIncident {
    source: String,
    signature: String,
    visitor_triggerable: bool,
    origin: KnowledgeOrigin,
    search_text: String,
    action: String,
}

impl KnownIncident {
    pub(crate) fn new(
        source: String,
        signature: String,
        visitor_triggerable: bool,
        origin: KnowledgeOrigin,
        search_text: String,
        action: String,
    ) -> Self {
        Self {
            source,
            signature,
            visitor_triggerable,
            origin,
            search_text,
            action,
        }
    }

    pub fn action(&self) -> &str {
        &self.action
    }

    pub fn search_text(&self) -> &str {
        &self.search_text
    }

    pub fn origin(&self) -> KnowledgeOrigin {
        self.origin
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn signature(&self) -> &str {
        &self.signature
    }

    pub fn visitor_triggerable(&self) -> bool {
        self.visitor_triggerable
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownMatch {
    pub source: String,
    pub visitor_triggerable: bool,
    pub origin: KnowledgeOrigin,
    pub action: String,
}

impl KnownMatch {
    pub(crate) fn answers_without_model(&self) -> bool {
        self.origin == KnowledgeOrigin::Operation && !self.visitor_triggerable
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Suspect {
    NewError {
        first: ErrorGroup,
        most_frequent: Option<ErrorGroup>,
    },
    IncreasedError {
        group: ErrorGroup,
        count_7d: u64,
    },
    NewWarning {
        group: ErrorGroup,
    },
    IncreasedWarning {
        group: ErrorGroup,
        count_7d: u64,
    },
    FirstChangedMetric {
        name: String,
        changed_at_unix: u64,
    },
    RelatedCommit {
        sha: String,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetricSeries {
    pub name: String,
    pub baseline: f64,
    pub floor: f64,
    pub points: Vec<(u64, f64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorGroup {
    pub fingerprint: String,
    pub logger: String,
    pub first_seen_unix: u64,
    pub count: usize,
    pub trace_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Evidence,
    Logs,
    Baseline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Analysis {
    Guess(Guess),
    Unknown,
    Skipped(SkipReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guess {
    cause: String,
    evidence: String,
    confidence: Confidence,
    cited_lines: Vec<usize>,
}

impl Guess {
    pub(crate) fn new(
        cause: String,
        evidence: String,
        confidence: Confidence,
        cited_lines: Vec<usize>,
    ) -> Self {
        Self {
            cause,
            evidence,
            confidence,
            cited_lines,
        }
    }

    pub fn cause(&self) -> &str {
        &self.cause
    }

    pub fn evidence(&self) -> &str {
        &self.evidence
    }

    pub fn confidence(&self) -> Confidence {
        self.confidence
    }

    pub fn cited_lines(&self) -> &[usize] {
        &self.cited_lines
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    High,
    Medium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    ModelTimeout,
    ModelUnavailable,
    InvalidAnswer,
    UnsupportedCitation,
    NoEvidence,
    KnownIncident,
    CallLimit,
}
