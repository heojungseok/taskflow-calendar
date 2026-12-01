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

        try (LlmConcurrencyLimiter.Permit held = limiter.acquire(LlmFeature.WEEKLY_SUMMARY)) {
            assertThatThrownBy(() -> limiter.acquire(LlmFeature.WEEKLY_SUMMARY))
                    .isInstanceOfSatisfying(LlmCallException.class, e -> {
                        assertThat(e.getErrorCode()).isEqualTo(ErrorCode.LLM_BUSY);
                        assertThat(e.getStatusCode()).isEqualTo(503);
                        assertThat(e.isTemporary()).isTrue();
                    });
        }
    }

    @Test
    @DisplayName("자리를 돌려주면 다음 호출이 들어간다")
    void releasedPermitIsReused() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(1, Duration.ofMillis(50)));

        limiter.acquire(LlmFeature.SEARCH_INTENT).close();

        try (LlmConcurrencyLimiter.Permit again = limiter.acquire(LlmFeature.SEARCH_INTENT)) {
            assertThat(again).isNotNull();
        }
    }

    @Test
    @DisplayName("기본값은 동시 4개, 검색 의도 대기 3초, 그 밖의 기능 10초다")
    void defaults() {
        LlmLimitProperties defaults = LlmLimitProperties.defaults();

        assertThat(defaults.concurrency()).isEqualTo(4);
        assertThat(defaults.waitFor(LlmFeature.SEARCH_INTENT)).isEqualTo(Duration.ofSeconds(3));
        assertThat(defaults.waitFor(LlmFeature.WEEKLY_SUMMARY)).isEqualTo(Duration.ofSeconds(10));
        assertThat(defaults.waitFor(LlmFeature.RECOMMENDATION)).isEqualTo(Duration.ofSeconds(10));
        assertThat(defaults.costOf(LlmFeature.WEEKLY_SUMMARY)).isEqualTo(1);
    }
}
