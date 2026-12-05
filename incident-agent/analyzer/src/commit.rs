use std::path::Path;

use crate::fingerprint::fingerprint;
use crate::logline::parse_error;
use crate::model::{Commit, ErrorGroup, Evidence, Suspect};
use crate::stack::summarize;

pub(crate) fn related_commit(evidence: &Evidence, new_error: &Suspect) -> Option<Suspect> {
    let Suspect::NewError {
        first,
        most_frequent,
    } = new_error
    else {
        return None;
    };
    [Some(first), most_frequent.as_ref()]
        .into_iter()
        .flatten()
        .find_map(|group| find_commit(evidence, group))
        .map(|commit| Suspect::RelatedCommit {
            sha: commit.sha.clone(),
        })
}

fn find_commit<'a>(evidence: &'a Evidence, group: &ErrorGroup) -> Option<&'a Commit> {
    let classes = [logger_class(group), origin_class(evidence, group)];
    evidence.commits.iter().find(|commit| {
        commit.files.iter().any(|file| {
            classes
                .iter()
                .flatten()
                .any(|class| stem(file) == Some(class))
        })
    })
}

pub(crate) fn logger_class(group: &ErrorGroup) -> Option<String> {
    group.logger.rsplit('.').next().map(str::to_owned)
}

pub(crate) fn origin_class(evidence: &Evidence, group: &ErrorGroup) -> Option<String> {
    evidence
        .logs
        .iter()
        .filter(|line| fingerprint(&line.text).is_some_and(|f| f.text == group.fingerprint))
        .find_map(|line| {
            summarize(&parse_error(&line.text)?)?
                .origin_class()
                .map(str::to_owned)
        })
}

fn stem(file: &str) -> Option<&str> {
    Path::new(file).file_stem()?.to_str()
}
