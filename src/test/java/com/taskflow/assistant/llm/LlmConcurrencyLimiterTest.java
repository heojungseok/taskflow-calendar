package com.taskflow.assistant.llm;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import com.taskflow.common.ErrorCode;
import java.time.Duration;
import java.util.Map;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

class LlmConcurrencyLimiterTest {

    private static LlmLimitProperties properties(int concurrency, Duration wait) {
        return new LlmLimitProperties(20, 4, Map.of(), concurrency, wait, wait);
    }

    @Test
    @DisplayName("동시 호출 상한이 차 있으면 대기 시간 뒤 LLM_BUSY(503, 일시적 실패)로 끝낸다")
    void rejectsWhenAllPermitsAreHeldPastWait() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(1, Duration.ofMillis(50)));

        assertThatThrownBy(() -> limiter.run(
                        LlmFeature.WEEKLY_SUMMARY, () -> limiter.run(LlmFeature.WEEKLY_SUMMARY, () -> "inner")))
                .isInstanceOfSatisfying(LlmCallException.class, e -> {
                    assertThat(e.getErrorCode()).isEqualTo(ErrorCode.LLM_BUSY);
                    assertThat(e.getStatusCode()).isEqualTo(503);
                    assertThat(e.isTemporary()).isTrue();
                });
    }

    @Test
    @DisplayName("호출이 실패해도 자리를 돌려줘 다음 호출이 들어간다")
    void releasedPermitIsReused() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(1, Duration.ofMillis(50)));

        assertThatThrownBy(() -> limiter.run(LlmFeature.SEARCH_INTENT, () -> {
                    throw new IllegalStateException("boom");
                }))
                .isInstanceOf(IllegalStateException.class);

        assertThat(limiter.run(LlmFeature.SEARCH_INTENT, () -> "again")).isEqualTo("again");
    }

    @Test
    @DisplayName("설정이 없으면 기본값은 동시 4개, 검색 의도 대기 3초, 그 밖의 기능 10초, 차감 1이다")
    void defaults() {
        LlmLimitProperties defaults = new org.springframework.boot.context.properties.bind.Binder(
                        new org.springframework.boot.context.properties.source.MapConfigurationPropertySource(Map.of()))
                .bindOrCreate("llm.limits", LlmLimitProperties.class);

        assertThat(defaults.concurrency()).isEqualTo(4);
        assertThat(defaults.waitFor(LlmFeature.SEARCH_INTENT)).isEqualTo(Duration.ofSeconds(3));
        assertThat(defaults.waitFor(LlmFeature.WEEKLY_SUMMARY)).isEqualTo(Duration.ofSeconds(10));
        assertThat(defaults.waitFor(LlmFeature.RECOMMENDATION)).isEqualTo(Duration.ofSeconds(10));
        assertThat(defaults.costOf(LlmFeature.WEEKLY_SUMMARY)).isEqualTo(1);
    }
}
