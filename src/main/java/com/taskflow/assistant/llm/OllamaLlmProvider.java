package com.taskflow.assistant.llm;

import com.taskflow.common.ErrorCode;
import java.net.http.HttpClient;
import java.net.http.HttpTimeoutException;
import java.time.Duration;
import org.springframework.ai.ollama.OllamaChatModel;
import org.springframework.ai.ollama.api.OllamaApi;
import org.springframework.ai.ollama.api.OllamaChatOptions;
import org.springframework.http.client.JdkClientHttpRequestFactory;
import org.springframework.web.client.DefaultResponseErrorHandler;
import org.springframework.web.client.RestClient;
import org.springframework.web.client.RestClientResponseException;
import tools.jackson.databind.ObjectMapper;

public class OllamaLlmProvider implements LlmProvider {

    private static final Duration CONNECT_TIMEOUT = Duration.ofSeconds(5);

    private final OllamaLlmProperties properties;
    private final ObjectMapper objectMapper;
    private final OllamaChatModel chatModel;
    private final OllamaChatModel searchIntentModel;

    public OllamaLlmProvider(OllamaLlmProperties properties, ObjectMapper objectMapper) {
        this.properties = properties;
        this.objectMapper = objectMapper;
        this.chatModel = createModel(properties.getTimeoutSeconds());
        this.searchIntentModel = createModel(properties.getSearchIntentTimeoutSeconds());
    }

    @Override
    public String name() {
        return "ollama";
    }

    @Override
    public String model(LlmFeature feature) {
        return properties.getModel();
    }

    @Override
    public LlmResponse generate(LlmRequest request) {
        long startedAt = System.currentTimeMillis();
        try {
            OllamaChatModel model = request.feature() == LlmFeature.SEARCH_INTENT ? searchIntentModel : chatModel;
            return SpringAiChat.call(model, request, options(request));
        } catch (RuntimeException e) {
            throw classify(e, System.currentTimeMillis() - startedAt);
        }
    }

    OllamaChatOptions options(LlmRequest request) {
        OllamaChatOptions.Builder builder = OllamaChatOptions.builder();
        builder.model(properties.getModel());
        builder.outputSchema(objectMapper.writeValueAsString(request.responseSchema()));
        builder.disableThinking();
        builder.keepAlive(properties.getKeepAlive());
        builder.numCtx(properties.getNumCtx());
        if (request.temperature() != null) {
            builder.temperature(request.temperature());
        }
        if (request.topK() != null) {
            builder.topK(request.topK());
        }
        if (request.topP() != null) {
            builder.topP(request.topP());
        }
        return builder.build();
    }

    LlmCallException classify(Throwable error, long latencyMs) {
        for (Throwable cause = error; cause != null; cause = cause.getCause()) {
            if (cause instanceof RestClientResponseException response) {
                return fromStatus(response.getStatusCode().value(), latencyMs);
            }
            if (cause instanceof HttpTimeoutException) {
                return LlmCallException.of(ErrorCode.LLM_TIMEOUT, "Ollama request timed out", 0, latencyMs);
            }
        }
        return LlmCallException.of(
                ErrorCode.LLM_UPSTREAM_TEMPORARY_FAILURE, "Ollama request failed: " + error.getMessage(), 0, latencyMs);
    }

    private LlmCallException fromStatus(int status, long latencyMs) {
        if (status >= 500) {
            return LlmCallException.of(
                    ErrorCode.LLM_UPSTREAM_TEMPORARY_FAILURE, "Ollama temporary failure", status, latencyMs);
        }
        return LlmCallException.of(ErrorCode.LLM_CONFIG_INVALID, "Ollama configuration is invalid", status, latencyMs);
    }

    private OllamaChatModel createModel(int timeoutSeconds) {
        HttpClient httpClient =
                HttpClient.newBuilder().connectTimeout(CONNECT_TIMEOUT).build();
        JdkClientHttpRequestFactory requestFactory = new JdkClientHttpRequestFactory(httpClient);
        requestFactory.setReadTimeout(Duration.ofSeconds(timeoutSeconds));
        OllamaApi api = OllamaApi.builder()
                .baseUrl(properties.getBaseUrl())
                .restClientBuilder(RestClient.builder().requestFactory(requestFactory))
                .responseErrorHandler(new DefaultResponseErrorHandler())
                .build();
        return OllamaChatModel.builder()
                .ollamaApi(api)
                .retryTemplate(NoRetry.template())
                .build();
    }
}
