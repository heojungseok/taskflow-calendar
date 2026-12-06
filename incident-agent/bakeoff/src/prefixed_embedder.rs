use analyzer::{Embedder, ModelError};

pub(crate) const QUERY_PREFIX: &str = "task: search result | query: ";
pub(crate) const DOCUMENT_PREFIX: &str = "title: none | text: ";

pub(crate) struct Prefixed<E>(pub(crate) E);

impl<E: Embedder> Embedder for Prefixed<E> {
    fn embed(&self, text: &str) -> Result<Vec<f32>, ModelError> {
        self.0.embed(&format!("{DOCUMENT_PREFIX}{text}"))
    }

    fn embed_query(&self, text: &str) -> Result<Vec<f32>, ModelError> {
        self.0.embed(&format!("{QUERY_PREFIX}{text}"))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct Recorder(RefCell<Vec<String>>);

    impl Embedder for Recorder {
        fn embed(&self, text: &str) -> Result<Vec<f32>, ModelError> {
            self.0.borrow_mut().push(text.to_owned());
            Ok(vec![1.0])
        }
    }

    #[test]
    fn documents_and_queries_get_their_own_task_prefix() {
        let prefixed = Prefixed(Recorder(RefCell::default()));

        prefixed.embed("문서").unwrap();
        prefixed.embed_query("질의").unwrap();

        assert_eq!(
            *prefixed.0.0.borrow(),
            [
                "title: none | text: 문서",
                "task: search result | query: 질의"
            ]
        );
    }
}
