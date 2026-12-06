package com.taskflow.assistant.llm;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.Mockito.mock;

import com.taskflow.observability.TaskFlowMetrics;
import java.time.Instant;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.data.redis.connection.lettuce.LettuceConnectionFactory;
import org.springframework.data.redis.core.StringRedisTemplate;
import org.testcontainers.containers.GenericContainer;
import org.testcontainers.junit.jupiter.Container;
import org.testcontainers.junit.jupiter.Testcontainers;

@Testcontainers
class LlmUserQuotaRedisTest {

    private static final Instant T0 = Instant.parse("2026-12-01T00:00:00Z");

    @Container
    private static final GenericContainer<?> REDIS = new GenericContainer<>(
                    "redis:8.2-alpine@sha256:a7859ed111db3c1f5404a973a4747505d559fb5ca32d37e447afc0ef845a2103")
            .withExposedPorts(6379);

    private static LettuceConnectionFactory connectionFactory;
    private static StringRedisTemplate redis;

    private LlmUserQuota quota;

    @BeforeAll
    static void connect() {
        connectionFactory = new LettuceConnectionFactory(REDIS.getHost(), REDIS.getMappedPort(6379));
        connectionFactory.afterPropertiesSet();
        connectionFactory.start();
        redis = new StringRedisTemplate(connectionFactory);
    }

    @AfterAll
    static void disconnect() {
        connectionFactory.destroy();
    }

    @BeforeEach
    void setUp() {
        redis.getConnectionFactory().getConnection().serverCommands().flushAll();
        quota = new LlmUserQuota(redis, mock(TaskFlowMetrics.class), LlmLimitProperties.defaults());
    }

    @Test
    @DisplayName("한 사용자는 버킷 용량 20개를 한 번에 쓸 수 있고 21번째는 거절한다")
    void allowsBurstUpToCapacity() {
        for (int i = 0; i < 20; i++) {
            assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0)).isTrue();
        }

        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0)).isFalse();
    }

    @Test
    @DisplayName("다 쓴 버킷은 1분에 4개, 15초에 1개씩 다시 찬다")
    void refillsFourPerMinute() {
        for (int i = 0; i < 20; i++) {
            quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0);
        }

        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0.plusSeconds(14))).isFalse();
        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0.plusSeconds(15))).isTrue();
        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0.plusSeconds(15))).isFalse();
    }

    @Test
    @DisplayName("다시 차도 용량 20을 넘지 않는다")
    void refillIsCappedAtCapacity() {
        quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0);

        Instant muchLater = T0.plusSeconds(3600);
        for (int i = 0; i < 20; i++) {
            assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, muchLater)).isTrue();
        }
        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, muchLater)).isFalse();
    }

    @Test
    @DisplayName("시계가 뒤로 갔다 돌아와도 같은 시간을 두 번 보충하지 않는다")
    void clockGoingBackwardsDoesNotRefillTwice() {
        for (int i = 0; i < 19; i++) {
            quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0);
        }
        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0.minusSeconds(30))).isTrue();

        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0.plusSeconds(15))).isTrue();
        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0.plusSeconds(15))).isFalse();
    }

    @Test
    @DisplayName("사용자마다 버킷이 따로 있다")
    void bucketsAreSeparatedPerUser() {
        for (int i = 0; i < 20; i++) {
            quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0);
        }

        assertThat(quota.tryConsume(8L, LlmTier.GOOGLE, 1, T0)).isTrue();
    }

    @Test
    @DisplayName("차감량만큼 토큰을 쓰고, 남은 토큰보다 크면 거절하고 차감하지 않는다")
    void consumesCost() {
        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 19, T0)).isTrue();
        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 2, T0)).isFalse();
        assertThat(quota.tryConsume(7L, LlmTier.GOOGLE, 1, T0)).isTrue();
    }

    @Test
    @DisplayName("DEMO 사용자는 버킷 용량 12개를 쓰고 13번째는 거절하며 1분에 1개씩 다시 찬다")
    void demoTierHasSmallerBucket() {
        for (int i = 0; i < 12; i++) {
            assertThat(quota.tryConsume(9L, LlmTier.DEMO, 1, T0)).isTrue();
        }

        assertThat(quota.tryConsume(9L, LlmTier.DEMO, 1, T0)).isFalse();
        assertThat(quota.tryConsume(9L, LlmTier.DEMO, 1, T0.plusSeconds(59))).isFalse();
        assertThat(quota.tryConsume(9L, LlmTier.DEMO, 1, T0.plusSeconds(60))).isTrue();
    }
}
