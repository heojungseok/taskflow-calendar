use crate::fingerprint::fingerprint_any_level;
use crate::model::{Alert, Evidence, Knowledge};
use crate::ports::{Embedder, ModelError};

const BACKEND: &str = "backend";
const MAX_QUERY_FINGERPRINTS: usize = 6;

pub struct KnowledgeIndex {
    entries: Vec<Entry>,
}

struct Entry {
    source: String,
    vector: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Nearest {
    pub source: String,
    pub score: f32,
}

impl Nearest {
    pub fn at_least(&self, threshold: f32) -> bool {
        self.score > 0.0 && self.score >= threshold
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Retrieval {
    Hit { source: String, score: f32 },
    Unknown,
}

impl KnowledgeIndex {
    pub fn build(knowledge: &Knowledge, embedder: &impl Embedder) -> Result<Self, ModelError> {
        let entries = knowledge
            .incidents()
            .iter()
            .map(|known| {
                Ok(Entry {
                    source: known.source().to_owned(),
                    vector: embedder.embed(known.search_text())?,
                })
            })
            .collect::<Result<_, ModelError>>()?;
        Ok(Self { entries })
    }

    pub fn nearest(
        &self,
        embedder: &impl Embedder,
        query: &str,
    ) -> Result<Option<Nearest>, ModelError> {
        if self.entries.is_empty() {
            return Ok(None);
        }
        let vector = embedder.embed_query(query)?;
        let mut best: Option<Nearest> = None;
        for entry in &self.entries {
            let score = cosine(&vector, &entry.vector);
            if score.is_finite() && best.as_ref().is_none_or(|b| score > b.score) {
                best = Some(Nearest {
                    source: entry.source.clone(),
                    score,
                });
            }
        }
        Ok(best)
    }

    pub fn retrieve(&self, embedder: &impl Embedder, query: &str, threshold: f32) -> Retrieval {
        match self.nearest(embedder, query) {
            Ok(Some(nearest)) if nearest.at_least(threshold) => Retrieval::Hit {
                source: nearest.source,
                score: nearest.score,
            },
            _ => Retrieval::Unknown,
        }
    }
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let (na, nb) = (norm(a), norm(b));
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na * nb)
    }
}

pub fn retrieval_query(alerts: &[Alert], evidence: &Evidence) -> String {
    let mut names: Vec<&str> = Vec::new();
    for alert in alerts {
        if !names.contains(&alert.name.as_str()) {
            names.push(&alert.name);
        }
    }
    let mut lines: Vec<String> = names.iter().map(|name| format!("알림: {name}")).collect();
    lines.extend(frequent_fingerprints(evidence));
    lines.join("\n")
}

fn frequent_fingerprints(evidence: &Evidence) -> Vec<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for log in evidence
        .logs
        .iter()
        .filter(|log| log.service.as_str() == BACKEND)
    {
        let Some(found) = fingerprint_any_level(&log.text) else {
            continue;
        };
        match counts.iter_mut().find(|(text, _)| *text == found.text) {
            Some((_, count)) => *count += 1,
            None => counts.push((found.text, 1)),
        }
    }
    counts.sort_by_key(|(text, count)| (!text.starts_with("ERROR "), std::cmp::Reverse(*count)));
    counts
        .into_iter()
        .take(MAX_QUERY_FINGERPRINTS)
        .map(|(text, _)| text)
        .collect()
}
