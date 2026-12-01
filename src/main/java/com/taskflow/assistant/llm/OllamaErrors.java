package com.taskflow.assistant.llm;

import com.taskflow.common.ErrorCode;
import java.net.http.HttpTimeoutException;
import org.springframework.web.client.RestClientResponseException;

public final class OllamaErrors {

    private OllamaErrors() {}

    public static LlmCallException classify(Throwable error, long latencyMs) {
        if (error instanceof LlmCallException classified) {
            return classified;
        }
        for (Throwable cause = error; cause != null; cause = cause.getCause()) {
            if (cause instanceof RestClientResponseException response) {
                return fromStatus(response.getStatusCode().value(), latencyMs);
            }
            if (cause instanceof HttpTimeoutException) {
                return new LlmCallException(ErrorCode.LLM_TIMEOUT, "Ollama request timed out", 0, latencyMs);
            }
        }
        return new LlmCallException(
                ErrorCode.LLM_UPSTREAM_TEMPORARY_FAILURE, "Ollama request failed: " + error.getMessage(), 0, latencyMs);
    }

    private static LlmCallException fromStatus(int status, long latencyMs) {
        if (status >= 500) {
            return new LlmCallException(
                    ErrorCode.LLM_UPSTREAM_TEMPORARY_FAILURE, "Ollama temporary failure", status, latencyMs);
        }
        return new LlmCallException(ErrorCode.LLM_CONFIG_INVALID, "Ollama configuration is invalid", status, latencyMs);
    }
}
