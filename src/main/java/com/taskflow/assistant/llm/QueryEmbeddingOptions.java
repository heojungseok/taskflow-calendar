package com.taskflow.assistant.llm;

import org.springframework.ai.embedding.EmbeddingOptions;

public record QueryEmbeddingOptions() implements EmbeddingOptions {

    @Override
    public String getModel() {
        return null;
    }

    @Override
    public Integer getDimensions() {
        return null;
    }
}
