package com.taskflow.identity.user;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyInt;
import static org.mockito.ArgumentMatchers.eq;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.verify;

import com.taskflow.common.ErrorCode;
import com.taskflow.common.exception.BusinessException;
import com.taskflow.common.ratelimit.RedisSlidingWindowLog;
import com.taskflow.observability.TaskFlowMetrics;
import java.time.Clock;
import java.time.Duration;
import java.time.Instant;
import java.time.ZoneOffset;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.CsvSource;
import org.springframework.data.redis.RedisConnectionFailureException;

class GoogleUsagePolicyTest {

    private static final Instant NOW = Instant.parse("2026-12-01T00:00:00Z");

    private RedisSlidingWindowLog window;
    private TaskFlowMetrics metrics;
    private GoogleUsagePolicy policy;
    private User user;

    @BeforeEach
    void setUp() {
        window = mock(RedisSlidingWindowLog.class);
        metrics = mock(TaskFlowMetrics.class);
        policy = new GoogleUsagePolicy(window, metrics, Clock.fixed(NOW, ZoneOffset.UTC));
        user = mock(User.class);
        given(user.getId()).willReturn(7L);
        given(window.tryAcquire(any(), any(), any(), anyInt())).willReturn(true);
    }

    @ParameterizedTest
    @CsvSource({"PROJECT, 50", "TASK, 2000"})
    @DisplayName("Google 사용자는 리소스 개수 상한에 닿으면 RESOURCE_LIMIT로 거절한다")
    void rejectsCreateAtResourceLimit(UsageResource resource, long limit) {
        BusinessException error =
                assertThrows(BusinessException.class, () -> policy.beforeCreate(user, resource, () -> limit));

        assertEquals(ErrorCode.RESOURCE_LIMIT, error.getErrorCode());
    }

    @Test
    @DisplayName("Google 사용자의 변경은 사용자별 24시간 창에서 1,000회까지 센다")
    void countsMutationInDailyWindowPerUser() {
        policy.beforeMutation(user);

        verify(window).tryAcquire(eq("usage:mutation:7"), eq(NOW), eq(Duration.ofHours(24)), eq(1000));
    }

    @Test
    @DisplayName("Google 사용자는 24시간 창이 차면 MUTATION_LIMIT로 거절한다")
    void rejectsMutationWhenWindowIsFull() {
        given(window.tryAcquire(any(), any(), any(), anyInt())).willReturn(false);

        BusinessException error = assertThrows(BusinessException.class, () -> policy.beforeMutation(user));

        assertEquals(ErrorCode.MUTATION_LIMIT, error.getErrorCode());
    }

    @Test
    @DisplayName("Google 사용자의 생성도 변경 횟수 창에 들어간다")
    void countsCreateAsMutation() {
        policy.beforeCreate(user, UsageResource.TASK, () -> 0L);

        verify(window).tryAcquire(eq("usage:mutation:7"), eq(NOW), eq(Duration.ofHours(24)), eq(1000));
    }

    @Test
    @DisplayName("Redis를 쓸 수 없으면 변경을 허용하고 지표를 남긴다")
    void allowsMutationWhenRedisIsUnavailable() {
        given(window.tryAcquire(any(), any(), any(), anyInt())).willThrow(new RedisConnectionFailureException("down"));

        policy.beforeMutation(user);

        verify(metrics).rateLimiterUnavailable("google_mutation");
    }
}
