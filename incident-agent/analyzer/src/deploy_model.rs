use crate::model::MetricSeries;

#[derive(Debug, Clone, PartialEq)]
pub struct DeployFacts {
    pub sha: String,
    pub observing_since_unix: u64,
    pub settled_at_unix: Option<u64>,
    pub rollbackable: bool,
    pub before: Vec<MetricSeries>,
    pub target_ran_secs: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blame {
    Certain,
    Ambiguous {
        unmet: Vec<Condition>,
    },
    NotDeploy,
    Pending {
        unmet: Vec<Condition>,
        deploy_sha: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    FirstSeenInDeploy,
    ChangedSource,
    Proximity,
    External,
    Infra,
    HealthyBefore,
    Burst,
}

impl Condition {
    const ALL: [Condition; 7] = [
        Self::FirstSeenInDeploy,
        Self::ChangedSource,
        Self::Proximity,
        Self::External,
        Self::Infra,
        Self::HealthyBefore,
        Self::Burst,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::FirstSeenInDeploy => "first_seen_in_deploy",
            Self::ChangedSource => "changed_source",
            Self::Proximity => "proximity",
            Self::External => "external",
            Self::Infra => "infra",
            Self::HealthyBefore => "healthy_before",
            Self::Burst => "burst",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|condition| condition.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::FirstSeenInDeploy => "이번 배포에서 처음 나온 오류",
            Self::ChangedSource => "바뀐 파일에서 난 오류",
            Self::Proximity => "배포 직후 시작",
            Self::External => "외부 의존 배제",
            Self::Infra => "인프라 정상",
            Self::HealthyBefore => "배포 전 정상",
            Self::Burst => "폭발형",
        }
    }
}
