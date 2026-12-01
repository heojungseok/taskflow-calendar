use std::fs::{self, OpenOptions};
use std::io::{self, Write};

use contract::{ActionResult, RequestId};
use tempfile::NamedTempFile;

use crate::Paths;

pub(crate) fn claim(paths: &Paths, id: &RequestId) -> io::Result<bool> {
    fs::create_dir_all(&paths.used_dir)?;
    let marker = paths.used_dir.join(id.as_str());
    match OpenOptions::new().write(true).create_new(true).open(marker) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) fn record(paths: &Paths, result: &ActionResult) -> io::Result<()> {
    let body = serde_json::to_vec(result).map_err(io::Error::other)?;
    let id = result.request_id().as_str();
    fs::write(paths.used_dir.join(id), &body)?;
    write_result(paths, id, &body)
}

pub(crate) fn publish(paths: &Paths, result: &ActionResult) -> io::Result<()> {
    let body = serde_json::to_vec(result).map_err(io::Error::other)?;
    write_result(paths, result.request_id().as_str(), &body)
}

fn write_result(paths: &Paths, id: &str, body: &[u8]) -> io::Result<()> {
    fs::create_dir_all(&paths.results_dir)?;
    let mut temp = NamedTempFile::new_in(&paths.results_dir)?;
    temp.write_all(body)?;
    temp.persist(paths.results_dir.join(format!("{id}.json")))
        .map_err(|error| error.error)?;
    Ok(())
}
