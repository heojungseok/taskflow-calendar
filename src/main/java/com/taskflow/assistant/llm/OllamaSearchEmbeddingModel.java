package com.taskflow.assistant.llm;

import org.springframework.ai.document.Document;
import org.springframework.ai.embedding.EmbeddingModel;
import org.springframework.ai.embedding.EmbeddingRequest;
import org.springframework.ai.embedding.EmbeddingResponse;

public class OllamaSearchEmbeddingModel implements EmbeddingModel {

    private final EmbeddingModel documentModel;
    private final EmbeddingModel queryModel;

    public OllamaSearchEmbeddingModel(EmbeddingModel documentModel, EmbeddingModel queryModel) {
        this.documentModel = documentModel;
        this.queryModel = queryModel;
    }

    @Override
    public EmbeddingResponse call(EmbeddingRequest request) {
        EmbeddingModel model = request.getOptions() instanceof QueryEmbeddingOptions ? queryModel : documentModel;
        return model.call(request);
    }

    @Override
    public float[] embed(Document document) {
        return documentModel.embed(document);
    }
}
