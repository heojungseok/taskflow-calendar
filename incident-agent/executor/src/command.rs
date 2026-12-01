use contract::GitSha;

use crate::guard::Approved;
use crate::liveness::AutoRestart;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proof(());

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    #[non_exhaustive]
    RestartBackend { proof: Proof },
    #[non_exhaustive]
    RollbackBackend {
        observed: GitSha,
        target: GitSha,
        proof: Proof,
    },
}

impl Command {
    pub(crate) fn restart(_approved: &Approved) -> Self {
        Self::RestartBackend { proof: Proof(()) }
    }

    pub(crate) fn restart_unattended(_allowed: &AutoRestart) -> Self {
        Self::RestartBackend { proof: Proof(()) }
    }

    pub(crate) fn rollback(observed: GitSha, target: GitSha, _approved: &Approved) -> Self {
        Self::RollbackBackend {
            observed,
            target,
            proof: Proof(()),
        }
    }
}
