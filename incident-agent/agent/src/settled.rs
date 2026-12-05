use std::path::PathBuf;

use contract::GitSha;
use incident::{DeployScope, Event};

use crate::journal;

pub(crate) struct SettledWatch {
    journal: PathBuf,
    last: Option<GitSha>,
}

impl SettledWatch {
    pub(crate) fn new(journal: PathBuf) -> Self {
        let last = journal::last_deploy(&journal)
            .filter(|deploy| deploy.scope == DeployScope::Backend)
            .map(|deploy| deploy.sha);
        Self { journal, last }
    }

    pub(crate) fn poll(&mut self) -> Option<Event> {
        let deploy = journal::last_deploy(&self.journal)?;
        if deploy.scope != DeployScope::Backend || self.last.as_ref() == Some(&deploy.sha) {
            return None;
        }
        self.last = Some(deploy.sha.clone());
        Some(Event::DeploySettled(deploy))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use incident::Event;

    use super::*;

    const A: &str = "1f2a9320000000000000000000000000000000ab";
    const B: &str = "e48a8e1a0ec361934fd097afaa9ddd0e48cb0c69";

    fn row(time: &str, sha: &str, state: &str) -> String {
        format!("{time}\t{sha}\t{state}\tbackend\t42\thash\n")
    }

    #[test]
    fn p2_backend_배포가_자리잡으면_한_번만_알린다() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.tsv");
        let observing = row("2025-11-26T00:00:00Z", A, "success")
            + &row("2025-11-26T01:00:00Z", B, "deployment-running")
            + &row("2025-11-26T01:02:00Z", B, "observing");
        fs::write(&path, &observing).unwrap();
        let mut watch = SettledWatch::new(path.clone());

        let while_observing = watch.poll();
        fs::write(
            &path,
            observing + &row("2025-11-26T01:17:00Z", B, "success"),
        )
        .unwrap();
        let settled = watch.poll();
        let again = watch.poll();

        assert!(while_observing.is_none());
        assert!(matches!(settled, Some(Event::DeploySettled(d)) if d.sha.as_str() == B));
        assert!(again.is_none());
    }

    #[test]
    fn r1_시작할_때_이미_자리잡은_배포는_알리지_않는다() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.tsv");
        fs::write(
            &path,
            row("2025-11-26T00:00:00Z", A, "success")
                + &row("2025-11-26T01:00:00Z", B, "deployment-running")
                + &row("2025-11-26T01:02:00Z", B, "observing")
                + &row("2025-11-26T01:17:00Z", B, "success"),
        )
        .unwrap();

        assert!(SettledWatch::new(path).poll().is_none());
    }
}
