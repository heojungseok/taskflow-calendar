use incident::{IncidentError, IncidentReader};

use crate::Sources;

pub(crate) fn open(sources: &Sources) -> Result<IncidentReader, String> {
    IncidentReader::open(&sources.db_path).map_err(|error| failure("열 수 없다", &error))
}

pub(crate) fn failure(action: &str, error: &IncidentError) -> String {
    format!("사건 저장소를 {action} ({:?})", error.kind())
}
