package com.taskflow.assistant.llm;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyInt;
import static org.mockito.ArgumentMatchers.anyLong;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.verify;

import com.taskflow.common.ErrorCode;
import com.taskflow.identity.security.SecurityContextHelper;
import com.taskflow.identity.user.Provider;
import com.taskflow.observability.TaskFlowMetrics;
import java.time.Clock;
import java.time.Duration;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.List;
import java.util.Map;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.security.authentication.UsernamePasswordAuthenticationToken;
import org.springframework.security.core.context.SecurityContextHolder;

class LlmCallGateTest {

    private static final Instant NOW = Instant.parse("2026-12-01T00:00:00Z");

    private LlmUserQuota quota;
    private TaskFlowMetrics metrics;
    private LlmCallGate gate;

    @BeforeEach
    void setUp() {
        quota = mock(LlmUserQuota.class);
        metrics = mock(TaskFlowMetrics.class);
        LlmLimitProperties properties = new LlmLimitProperties(
                20,
                4,
                Map.of(),
                1,
                Duration.ofMillis(50),
                Duration.ofMillis(50),
                2,
                LlmLimitProperties.Demo.defaults());
        gate = new LlmCallGate(
                quota, new LlmConcurrencyLimiter(properties), properties, Clock.fixed(NOW, ZoneOffset.UTC), metrics);
    }

    @AfterEach
    void clearContext() {
        SecurityContextHolder.clearContext();
    }

    @Test
    @DisplayName("로그인한 사용자의 버킷이 비었으면 LLM을 부르지 않고 LLM_USER_LIMIT(429)로 끝낸다")
    void rejectsWhenUserQuotaIsEmpty() {
        signIn(7L);
        given(quota.tryConsume(7L, LlmTier.GOOGLE, 1, NOW)).willReturn(false);
        AtomicInteger calls = new AtomicInteger();

        assertThatThrownBy(() -> gate.call(LlmFeature.WEEKLY_SUMMARY, () -> {
                    calls.incrementAndGet();
                    return null;
                }))
                .isInstanceOfSatisfying(LlmCallException.class, e -> {
                    assertThat(e.getErrorCode()).isEqualTo(ErrorCode.LLM_USER_LIMIT);
                    assertThat(e.getStatusCode()).isEqualTo(429);
                });
        assertThat(calls).hasValue(0);
        verify(metrics).llmLimited("user_limit", "weekly_summary");
    }

    @Test
    @DisplayName("동시성 자리를 못 받아 LLM_BUSY로 끝나면 사용자 토큰을 쓰지 않고 거절 지표를 남긴다")
    void recordsBusyRejection() {
        signIn(7L);
        given(quota.tryConsume(7L, LlmTier.GOOGLE, 1, NOW)).willReturn(true);

        assertThatThrownBy(() ->
                        gate.call(LlmFeature.RECOMMENDATION, () -> gate.call(LlmFeature.RECOMMENDATION, () -> "inner")))
                .isInstanceOfSatisfying(
                        LlmCallException.class,
                        e -> assertThat(e.getErrorCode()).isEqualTo(ErrorCode.LLM_BUSY));

        verify(metrics).llmLimited("busy", "recommendation");
        verify(quota, org.mockito.Mockito.times(1)).tryConsume(7L, LlmTier.GOOGLE, 1, NOW);
    }

    @Test
    @DisplayName("사용자 동시 상한에서 LLM_BUSY로 끝나면 토큰을 쓰지 않고 user_busy 지표를 남긴다")
    void recordsUserBusyRejection() {
        signIn(7L);
        given(quota.tryConsume(7L, LlmTier.GOOGLE, 1, NOW)).willReturn(true);
        LlmLimitProperties properties = new LlmLimitProperties(
                20,
                4,
                Map.of(),
                4,
                Duration.ofMillis(50),
                Duration.ofMillis(50),
                2,
                LlmLimitProperties.Demo.defaults());
        LlmCallGate userCapped = new LlmCallGate(
                quota, new LlmConcurrencyLimiter(properties), properties, Clock.fixed(NOW, ZoneOffset.UTC), metrics);

        assertThatThrownBy(() -> userCapped.call(
                        LlmFeature.RECOMMENDATION,
                        () -> userCapped.call(
                                LlmFeature.RECOMMENDATION,
                                () -> userCapped.call(LlmFeature.RECOMMENDATION, () -> "third"))))
                .isInstanceOf(LlmUserBusyException.class);

        verify(metrics).llmLimited("user_busy", "recommendation");
        verify(quota, org.mockito.Mockito.times(2)).tryConsume(7L, LlmTier.GOOGLE, 1, NOW);
    }

    @Test
    @DisplayName("버킷이 남아 있으면 기능의 차감량만큼 쓰고 LLM을 부른다")
    void callsWhenQuotaAllows() {
        signIn(7L);
        given(quota.tryConsume(7L, LlmTier.GOOGLE, 1, NOW)).willReturn(true);

        String result = gate.call(LlmFeature.SEARCH_INTENT, () -> "ok");

        assertThat(result).isEqualTo("ok");
    }

    @Test
    @DisplayName("로그인 사용자가 없는 호출은 버킷을 보지 않는다")
    void skipsQuotaWithoutUser() {
        gate.call(LlmFeature.RECOMMENDATION, () -> "ok");

        verify(quota, never()).tryConsume(anyLong(), any(LlmTier.class), anyInt(), any());
    }

    @Test
    @DisplayName("DEMO 사용자는 DEMO 한도로 버킷을 쓰고 LLM을 부른다")
    void demoUserConsumesDemoTier() {
        signIn(8L, Provider.DEMO);
        given(quota.tryConsume(8L, LlmTier.DEMO, 1, NOW)).willReturn(true);

        assertThat(gate.call(LlmFeature.SEARCH_INTENT, () -> "demo")).isEqualTo("demo");

        verify(quota).tryConsume(8L, LlmTier.DEMO, 1, NOW);
    }

    @Test
    @DisplayName("LLM 권한이 없는 로그인 사용자는 버킷도 LLM도 쓰지 못한다")
    void rejectsAuthenticatedUserWithoutLlmAuthority() {
        SecurityContextHolder.getContext()
                .setAuthentication(new UsernamePasswordAuthenticationToken(9L, null, List.of()));
        AtomicInteger calls = new AtomicInteger();

        assertThatThrownBy(() -> gate.call(LlmFeature.SEARCH_INTENT, () -> {
                    calls.incrementAndGet();
                    return null;
                }))
                .isInstanceOfSatisfying(LlmCallException.class, e -> {
                    assertThat(e.getErrorCode()).isEqualTo(ErrorCode.LLM_NOT_PERMITTED);
                    assertThat(e.getStatusCode()).isEqualTo(403);
                });

        assertThat(calls).hasValue(0);
        verify(metrics).llmLimited("not_permitted", "search_intent");
        verify(quota, never()).tryConsume(anyLong(), any(LlmTier.class), anyInt(), any());
    }

    @Test
    @DisplayName("LLM 호출이 실패해도 동시성 자리를 돌려준다")
    void releasesPermitWhenCallFails() {
        RuntimeException boom = new IllegalStateException("boom");

        assertThatThrownBy(() -> gate.call(LlmFeature.RECOMMENDATION, () -> {
                    throw boom;
                }))
                .isSameAs(boom);

        assertThat(gate.call(LlmFeature.RECOMMENDATION, () -> "next")).isEqualTo("next");
    }

    private static void signIn(long userId) {
        signIn(userId, Provider.GOOGLE);
    }

    private static void signIn(long userId, Provider provider) {
        SecurityContextHolder.getContext()
                .setAuthentication(new UsernamePasswordAuthenticationToken(
                        userId, null, SecurityContextHelper.authoritiesOf(provider)));
    }
}
