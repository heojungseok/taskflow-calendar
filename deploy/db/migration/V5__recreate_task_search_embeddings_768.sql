DROP TABLE task_search_embeddings;

CREATE TABLE task_search_embeddings (
    task_id bigint PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
    source_text text NOT NULL,
    text_hash varchar(64) NOT NULL,
    embedding vector(768) NOT NULL,
    updated_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_task_search_embeddings_updated_at ON task_search_embeddings(updated_at);

GRANT SELECT, INSERT, UPDATE, DELETE ON task_search_embeddings TO taskflow_app;
