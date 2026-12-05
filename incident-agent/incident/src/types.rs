use analyzer::{Alert, Report};
use contract::{ActionRequest, ActionResult, DiscordUserId, GitSha, Outcome, RevertPr, TotpCode};

#[derive(Debug, Clone)]
pub struct Settings {
    pub owner: DiscordUserId,
    pub daily_limit: u32,
    pub restart_after_secs: u64,
    pub burst_restart_after_secs: u64,
    pub button_ttl_secs: u64,
    pub rollback_window_secs: u64,
    pub recurrence_window_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposedAction {
    RestartBackend,
    Rollback { target_sha: GitSha },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeployScope {
    Frontend,
    Backend,
    Full,
    Migration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deploy {
    pub sha: GitSha,
    pub previous_sha: GitSha,
    pub scope: DeployScope,
    pub at_unix: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Correct,
    Wrong { actual_cause: String },
}

#[derive(Debug, Clone)]
pub struct Approval {
    pub incident: u64,
    pub action: ProposedAction,
    pub by: DiscordUserId,
    pub code: TotpCode,
    pub button_issued_at_unix: u64,
}

#[derive(Debug, Clone)]
pub enum Event {
    AlertsReceived(Vec<Alert>),
    Analyzed {
        batch: u64,
        reports: Vec<Report>,
        last_deploy: Option<Deploy>,
    },
    AlertsResolved(Vec<Alert>),
    Tick,
    VerdictGiven {
        incident: u64,
        by: DiscordUserId,
        verdict: Verdict,
    },
    ApprovalRequested(Approval),
    DeploySettled(Deploy),
    ExecutionResult(ActionResult),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ButtonState {
    Processing,
    Done { outcome: Outcome },
    Reopened,
    Expired,
    Superseded { by: u64 },
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum Notice {
    Incident {
        incident: u64,
        report: Report,
    },
    LimitExceeded(Vec<Alert>),
    Proposal {
        incident: u64,
        action: ProposedAction,
        issued_at_unix: u64,
    },
    Choice {
        incident: u64,
        target_sha: GitSha,
        issued_at_unix: u64,
    },
    Rejudged {
        incident: u64,
        blame: analyzer::Blame,
    },
    ProposalState {
        incident: u64,
        issued_at_unix: u64,
        state: ButtonState,
    },
    ManualOnly {
        incident: u64,
        reason: String,
    },
    ActionFinished {
        incident: u64,
        action: ProposedAction,
        outcome: Outcome,
        revert_pr: Option<RevertPr>,
    },
    AutoRestart {
        outcome: Outcome,
    },
    NoOpenProposal {
        incident: u64,
    },
    AlertJoined {
        incident: u64,
        alert: Alert,
    },
}

#[derive(Debug, Clone)]
pub enum Command {
    Analyze { batch: u64, alerts: Vec<Alert> },
    Post(Notice),
    WriteRequest(ActionRequest),
    SaveDraft { incident: u64, markdown: String },
}
