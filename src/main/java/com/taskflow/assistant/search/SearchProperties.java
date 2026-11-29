package com.taskflow.assistant.search;

import com.taskflow.assistant.llm.LlmSamplingProperties;
import org.springframework.boot.context.properties.ConfigurationProperties;
import org.springframework.stereotype.Component;

@Component
@ConfigurationProperties(prefix = "llm.search")
public class SearchProperties extends LlmSamplingProperties {

    private boolean semanticEnabled = true;
    private int embeddingDimensions = 768;
    private int lexicalCandidateLimit = 50;
    private int semanticCandidateLimit = 50;
    private int embeddingBatchSize = 16;
    private boolean schemaManagementEnabled;

    public boolean isSemanticEnabled() {
        return semanticEnabled;
    }

    public void setSemanticEnabled(boolean semanticEnabled) {
        this.semanticEnabled = semanticEnabled;
    }

    public int getEmbeddingDimensions() {
        return embeddingDimensions;
    }

    public void setEmbeddingDimensions(int embeddingDimensions) {
        this.embeddingDimensions = embeddingDimensions;
    }

    public int getLexicalCandidateLimit() {
        return lexicalCandidateLimit;
    }

    public void setLexicalCandidateLimit(int lexicalCandidateLimit) {
        this.lexicalCandidateLimit = lexicalCandidateLimit;
    }

    public int getSemanticCandidateLimit() {
        return semanticCandidateLimit;
    }

    public void setSemanticCandidateLimit(int semanticCandidateLimit) {
        this.semanticCandidateLimit = semanticCandidateLimit;
    }

    public int getEmbeddingBatchSize() {
        return embeddingBatchSize;
    }

    public void setEmbeddingBatchSize(int embeddingBatchSize) {
        this.embeddingBatchSize = embeddingBatchSize;
    }

    public boolean isSchemaManagementEnabled() {
        return schemaManagementEnabled;
    }

    public void setSchemaManagementEnabled(boolean schemaManagementEnabled) {
        this.schemaManagementEnabled = schemaManagementEnabled;
    }
}
