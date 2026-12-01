package com.taskflow.identity.auth;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.Mockito.mock;

import com.taskflow.common.ratelimit.RedisSlidingWindowLog;
import com.taskflow.observability.TaskFlowMetrics;
import java.time.Duration;
import java.time.Instant;
import java.util.Set;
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
class DemoIpLimiterRedisTest {

    private static final Instant T0 = Instant.parse("2026-12-01T00:00:00Z");
    private static final Duration WINDOW = Duration.ofHours(24);

    @Container
    private static final GenericContainer<?> REDIS = new GenericContainer<>(
                    "redis:8.2-alpine@sha256:a7859ed111db3c1f5404a973a4747505d559fb5ca32d37e447afc0ef845a2103")
            .withExposedPorts(6379);

    private static LettuceConnectionFactory connectionFactory;
    private static StringRedisTemplate redis;

    private DemoIpLimiter limiter;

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
        limiter = new DemoIpLimiter(new RedisSlidingWindowLog(redis), mock(TaskFlowMetrics.class), 7);
    }

    @Test
    @DisplayName("같은 IP는 24시간 안에 7번까지 허용하고 8번째는 거절한다")
    void sameIpIsAllowedSevenTimesWithinWindow() {
        for (int i = 0; i < 7; i++) {
            assertThat(limiter.tryAcquire("203.0.113.7", T0.plusSeconds(i))).isTrue();
        }

        assertThat(limiter.tryAcquire("203.0.113.7", T0.plusSeconds(60))).isFalse();
    }

    @Test
    @DisplayName("가장 오래된 기록이 24시간을 넘기면 그 한 자리만큼 다시 허용한다")
    void oldestEntryLeavesWindowAfterTwentyFourHours() {
        limiter.tryAcquire("203.0.113.7", T0);
        for (int i = 1; i < 7; i++) {
            limiter.tryAcquire("203.0.113.7", T0.plus(Duration.ofHours(23)));
        }

        assertThat(limiter.tryAcquire("203.0.113.7", T0.plus(WINDOW).minusMillis(1)))
                .isFalse();
        assertThat(limiter.tryAcquire("203.0.113.7", T0.plus(WINDOW))).isTrue();
        assertThat(limiter.tryAcquire("203.0.113.7", T0.plus(WINDOW).plusSeconds(1)))
                .isFalse();
    }

    @Test
    @DisplayName("IP마다 따로 세고, 키에는 IP 원문 대신 해시를 쓰며 24시간 만료가 걸린다")
    void ipsAreCountedSeparatelyUnderHashedExpiringKeys() {
        for (int i = 0; i < 7; i++) {
            limiter.tryAcquire("203.0.113.7", T0);
        }

        assertThat(limiter.tryAcquire("198.51.100.9", T0)).isTrue();
        Set<String> keys = redis.keys("demo:ip:*");
        assertThat(keys).hasSize(2).noneMatch(key -> key.contains("203.0.113.7") || key.contains("198.51.100.9"));
        assertThat(keys).allSatisfy(key -> assertThat(redis.getExpire(key)).isBetween(1L, WINDOW.toSeconds()));
    }

    @Test
    @DisplayName("IPv6는 같은 /64 대역을 한 IP로 센다")
    void ipv6AddressesInSameSlash64ShareOneCount() {
        for (int i = 1; i <= 7; i++) {
            assertThat(limiter.tryAcquire("2001:db8:1:2::" + Integer.toHexString(i), T0))
                    .isTrue();
        }

        assertThat(limiter.tryAcquire("2001:db8:1:2:ffff:ffff:ffff:ffff", T0)).isFalse();
        assertThat(limiter.tryAcquire("2001:db8:1:3::1", T0)).isTrue();
    }
}
