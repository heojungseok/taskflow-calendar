package com.taskflow.assistant.llm;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

class LlmClientTest {

    private static final LlmRequest SUMMARY =
            new LlmRequest(LlmFeature.WEEKLY_SUMMARY, "system", "user", Map.of("type", "object"), 0.2, null, null);

    @Test
    @DisplayName("제공자를 부르기 전에 호출 게이트를 거친다")
    void goesThroughCallGate() {
        RecordingProvider ollama = new RecordingProvider("ollama");
        LlmUserQuota quota = org.mockito.Mockito.mock(LlmUserQuota.class);
        org.mockito.BDDMockito.given(quota.tryConsume(
                        org.mockito.ArgumentMatchers.anyLong(),
                        org.mockito.ArgumentMatchers.any(LlmTier.class),
                        org.mockito.ArgumentMatchers.anyInt(),
                        org.mockito.ArgumentMatchers.any()))
                .willReturn(false);
        LlmLimitProperties limits = LlmLimitProperties.defaults();
        LlmClient client = new LlmClient(
                List.of(ollama),
                new LlmRoutingProperties(Map.of()),
                new LlmCallGate(
                        quota,
                        new LlmConcurrencyLimiter(limits),
                        limits,
                        java.time.Clock.systemUTC(),
                        org.mockito.Mockito.mock(com.taskflow.observability.TaskFlowMetrics.class)));
        org.springframework.security.core.context.SecurityContextHolder.getContext()
                .setAuthentication(new org.springframework.security.authentication.UsernamePasswordAuthenticationToken(
                        7L, null, List.of()));
        try {
            assertThatThrownBy(() -> client.generate(SUMMARY)).isInstanceOf(LlmCallException.class);
            assertThat(ollama.requests).isEmpty();
        } finally {
            org.springframework.security.core.context.SecurityContextHolder.clearContext();
        }
    }

    @Test
    @DisplayName("기능별 설정이 고른 제공자로 보낸다")
    void routesByFeature() {
        RecordingProvider other = new RecordingProvider("other");
        RecordingProvider ollama = new RecordingProvider("ollama");
        LlmClient client = new LlmClient(
                List.of(other, ollama),
                new LlmRoutingProperties(Map.of(LlmFeature.WEEKLY_SUMMARY, "ollama")),
                LlmCallGates.unlimited());

        LlmResponse response = client.generate(SUMMARY);

        assertThat(response.model()).isEqualTo("ollama-model");
        assertThat(ollama.requests).containsExactly(SUMMARY);
        assertThat(other.requests).isEmpty();
    }

    @Test
    @DisplayName("설정이 없는 기능은 ollama로 보낸다")
    void defaultsToOllama() {
        RecordingProvider ollama = new RecordingProvider("ollama");
        LlmClient client = new LlmClient(List.of(ollama), new LlmRoutingProperties(Map.of()), LlmCallGates.unlimited());

        client.generate(SUMMARY);

        assertThat(ollama.requests).containsExactly(SUMMARY);
    }

    @Test
    @DisplayName("기능이 지금 쓰는 제공자와 모델을 캐시 키용 이름으로 알려 준다")
    void modelIdFollowsRoute() {
        LlmClient client = new LlmClient(
                List.of(new RecordingProvider("other"), new RecordingProvider("ollama")),
                new LlmRoutingProperties(Map.of(LlmFeature.RECOMMENDATION, "other")),
                LlmCallGates.unlimited());

        assertThat(client.modelId(LlmFeature.WEEKLY_SUMMARY)).isEqualTo("ollama:ollama-model");
        assertThat(client.modelId(LlmFeature.RECOMMENDATION)).isEqualTo("other:other-model");
    }

    @Test
    @DisplayName("기능이 지금 쓰는 제공자 이름을 알려 준다")
    void providerNameFollowsRoute() {
        LlmClient client = new LlmClient(
                List.of(new RecordingProvider("other"), new RecordingProvider("ollama")),
                new LlmRoutingProperties(Map.of(LlmFeature.RECOMMENDATION, "other")),
                LlmCallGates.unlimited());

        assertThat(client.providerName(LlmFeature.WEEKLY_SUMMARY)).isEqualTo("ollama");
        assertThat(client.providerName(LlmFeature.RECOMMENDATION)).isEqualTo("other");
    }

    @Test
    @DisplayName("없는 제공자를 고르면 기동할 때 실패한다")
    void unknownProviderFailsFast() {
        assertThatThrownBy(() -> new LlmClient(
                        List.of(new RecordingProvider("ollama")),
                        new LlmRoutingProperties(Map.of(LlmFeature.SEARCH_INTENT, "openai")),
                        LlmCallGates.unlimited()))
                .isInstanceOf(IllegalStateException.class)
                .hasMessageContaining("openai");
    }

    private static final class RecordingProvider implements LlmProvider {

        private final String name;
        private final List<LlmRequest> requests = new ArrayList<>();

        private RecordingProvider(String name) {
            this.name = name;
        }

        @Override
        public String name() {
            return name;
        }

        @Override
        public String model(LlmFeature feature) {
            return name + "-model";
        }

        @Override
        public LlmResponse generate(LlmRequest request) {
            requests.add(request);
            return new LlmResponse("{}", name + "-model", "STOP", 1, 1, 2);
        }
    }
}
