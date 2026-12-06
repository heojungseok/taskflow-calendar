use crate::fingerprint::fingerprint;
use crate::model::{Evidence, Knowledge, KnownIncident, KnownMatch};

pub(crate) fn signature_matches(known: &KnownIncident, fingerprint: &str) -> bool {
    fingerprint.starts_with(known.signature())
}

pub(crate) fn match_known(knowledge: &Knowledge, evidence: &Evidence) -> Option<KnownMatch> {
    let fingerprints: Vec<String> = evidence
        .logs
        .iter()
        .filter_map(|line| fingerprint(&line.text))
        .map(|f| f.text)
        .collect();
    knowledge
        .incidents()
        .iter()
        .find(|known| {
            fingerprints
                .iter()
                .any(|text| signature_matches(known, text))
        })
        .map(|known| KnownMatch {
            source: known.source().to_owned(),
            visitor_triggerable: known.visitor_triggerable(),
            origin: known.origin(),
            action: known.action().to_owned(),
        })
}
