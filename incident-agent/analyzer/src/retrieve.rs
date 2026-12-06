use crate::model::Knowledge;
use crate::ports::{Embedder, ModelError};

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
        let vector = embedder.embed(query)?;
        let mut best: Option<Nearest> = None;
        for entry in &self.entries {
            let score = cosine(&vector, &entry.vector);
            if best.as_ref().is_none_or(|b| score > b.score) {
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
            Ok(Some(nearest)) if nearest.score >= threshold => Retrieval::Hit {
                source: nearest.source,
                score: nearest.score,
            },
            _ => Retrieval::Unknown,
        }
    }
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let (na, nb) = (norm(a), norm(b));
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na * nb)
    }
}
