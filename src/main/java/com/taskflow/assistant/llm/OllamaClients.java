package com.taskflow.assistant.llm;

import java.net.http.HttpClient;
import java.time.Duration;
import org.springframework.ai.embedding.EmbeddingModel;
import org.springframework.ai.ollama.OllamaEmbeddingModel;
import org.springframework.ai.ollama.api.OllamaApi;
import org.springframework.ai.ollama.api.OllamaEmbeddingOptions;
import org.springframework.http.client.JdkClientHttpRequestFactory;
import org.springframework.web.client.DefaultResponseErrorHandler;
import org.springframework.web.client.RestClient;

public final class OllamaClients {

    private static final Duration CONNECT_TIMEOUT = Duration.ofSeconds(5);

    private OllamaClients() {}

    static OllamaApi api(OllamaLlmProperties properties, int timeoutSeconds) {
        HttpClient httpClient =
                HttpClient.newBuilder().connectTimeout(CONNECT_TIMEOUT).build();
        JdkClientHttpRequestFactory requestFactory = new JdkClientHttpRequestFactory(httpClient);
        requestFactory.setReadTimeout(Duration.ofSeconds(timeoutSeconds));
        return OllamaApi.builder()
                .baseUrl(properties.getBaseUrl())
                .restClientBuilder(RestClient.builder().requestFactory(requestFactory))
                .responseErrorHandler(new DefaultResponseErrorHandler())
                .build();
    }

    public static EmbeddingModel searchEmbeddingModel(OllamaLlmProperties properties) {
        return new OllamaSearchEmbeddingModel(
                embeddingModel(properties, properties.getTimeoutSeconds()),
                embeddingModel(properties, properties.getSearchIntentTimeoutSeconds()));
    }

    private static EmbeddingModel embeddingModel(OllamaLlmProperties properties, int timeoutSeconds) {
        OllamaEmbeddingOptions options = OllamaEmbeddingOptions.builder()
                .model(properties.getEmbeddingModel())
                .keepAlive(properties.getKeepAlive())
                .build();
        return OllamaEmbeddingModel.builder()
                .ollamaApi(api(properties, timeoutSeconds))
                .options(options)
                .build();
    }
}
