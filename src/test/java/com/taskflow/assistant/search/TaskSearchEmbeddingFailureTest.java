package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.when;

import com.taskflow.assistant.llm.OllamaErrors;
import com.taskflow.common.ErrorCode;
import com.taskflow.observability.TaskFlowMetrics;
import io.micrometer.core.instrument.simple.SimpleMeterRegistry;
import java.net.ConnectException;
import java.net.http.HttpTimeoutException;
import java.nio.charset.StandardCharsets;
import java.util.stream.Stream;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.Arguments;
import org.junit.jupiter.params.provider.MethodSource;
import org.springframework.ai.embedding.EmbeddingModel;
import org.springframework.ai.embedding.EmbeddingRequest;
import org.springframework.http.HttpHeaders;
import org.springframework.http.HttpStatus;
import org.springframework.web.client.HttpClientErrorException;
import org.springframework.web.client.HttpServerErrorException;
import org.springframework.web.client.ResourceAccessException;

class TaskSearchEmbeddingFailureTest {

    static Stream<Arguments> failures() {
        return Stream.of(
                Arguments.of(
                        "404",
                        new HttpClientErrorException(
                                HttpStatus.NOT_FOUND,
                                "not found",
                                new HttpHeaders(),
                                new byte[0],
                                StandardCharsets.UTF_8),
                        ErrorCode.LLM_CONFIG_INVALID),
                Arguments.of(
                        "5xx",
                        new HttpServerErrorException(HttpStatus.INTERNAL_SERVER_ERROR),
                        ErrorCode.LLM_UPSTREAM_TEMPORARY_FAILURE),
                Arguments.of(
                        "연결 불가",
                        new ResourceAccessException("refused", new ConnectException("refused")),
                        ErrorCode.LLM_UPSTREAM_TEMPORARY_FAILURE),
                Arguments.of(
                        "타임아웃",
                        new ResourceAccessException("timeout", new HttpTimeoutException("timeout")),
                        ErrorCode.LLM_TIMEOUT));
    }

    @ParameterizedTest(name = "{0}")
    @MethodSource("failures")
    @DisplayName("Ollama 임베딩 실패는 분류돼 검색어 임베딩이 UNAVAILABLE을 돌려준다")
    void embedQueryIsUnavailableOnFailure(String name, RuntimeException failure, ErrorCode expected) {
        EmbeddingModel model = mock(EmbeddingModel.class);
        when(model.call(any(EmbeddingRequest.class))).thenThrow(failure);
        TaskSearchEmbeddingStore store = mock(TaskSearchEmbeddingStore.class);
        when(store.isAvailable()).thenReturn(true);
        TaskSearchEmbeddingService service = new TaskSearchEmbeddingService(
                new SearchProperties(),
                store,
                null,
                null,
                new TaskFlowMetrics(new SimpleMeterRegistry()),
                model,
                null,
                null);

        SemanticQuery query = service.embedQuery("배포");

        assertThat(query.status()).isEqualTo(SemanticSearchStatus.UNAVAILABLE);
        assertThat(query.vector()).isEmpty();
        assertThat(OllamaErrors.classify(failure, 0).getErrorCode()).isEqualTo(expected);
    }
}
