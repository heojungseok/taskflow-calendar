use std::path::PathBuf;

use crate::Paths;

const DEFAULT_BACKEND_CONTAINER: &str = "taskflow-public-backend-1";
const DEFAULT_DOCKER_PROGRAM: &str = "docker";

pub struct LivenessConfig {
    pub paths: Paths,
    pub restart_program: PathBuf,
    pub backend_container: String,
    pub docker_program: PathBuf,
}

impl LivenessConfig {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let required = |key: &str| get(key).ok_or_else(|| format!("{key} is not set"));
        Ok(Self {
            paths: Paths::new(
                PathBuf::from(required("EXECUTOR_RESULTS_DIR")?),
                PathBuf::from(required("EXECUTOR_STATE_DIR")?),
                PathBuf::from(required("EXECUTOR_DEPLOY_STATE_DIR")?),
            ),
            restart_program: PathBuf::from(required("EXECUTOR_RESTART_PROGRAM")?),
            backend_container: get("EXECUTOR_BACKEND_CONTAINER")
                .unwrap_or_else(|| DEFAULT_BACKEND_CONTAINER.to_owned()),
            docker_program: PathBuf::from(
                get("EXECUTOR_DOCKER_PROGRAM").unwrap_or_else(|| DEFAULT_DOCKER_PROGRAM.to_owned()),
            ),
        })
    }
}
