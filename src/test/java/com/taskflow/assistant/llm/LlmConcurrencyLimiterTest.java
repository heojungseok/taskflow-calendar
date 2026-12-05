package com.taskflow.assistant.llm;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import com.taskflow.common.ErrorCode;
import java.time.Duration;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

class LlmConcurrencyLimiterTest {

    private static final Long ALICE = 1L;
    private static final Long BOB = 2L;

    private static LlmLimitProperties properties(int concurrency, Duration wait) {
        return new LlmLimitProperties(20, 4, Map.of(), concurrency, wait, wait, 2);
    }

    @Test
    @DisplayName("동시 호출 상한이 차 있으면 대기 시간 뒤 LLM_BUSY(503, 일시적 실패)로 끝낸다")
    void rejectsWhenAllPermitsAreHeldPastWait() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(1, Duration.ofMillis(50)));

        assertThatThrownBy(() -> limiter.run(
                        LlmFeature.WEEKLY_SUMMARY,
                        ALICE,
                        () -> limiter.run(LlmFeature.WEEKLY_SUMMARY, BOB, () -> "inner")))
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

        assertThatThrownBy(() -> limiter.run(LlmFeature.SEARCH_INTENT, ALICE, () -> {
                    throw new IllegalStateException("boom");
                }))
                .isInstanceOf(IllegalStateException.class);

        assertThat(limiter.run(LlmFeature.SEARCH_INTENT, ALICE, () -> "again")).isEqualTo("again");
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
        assertThat(defaults.userConcurrency()).isEqualTo(2);
    }

    @Test
    @DisplayName("같은 사용자의 세 번째 동시 호출은 전체 자리가 남아도 기다리다 LLM_BUSY로 끝난다")
    void sameUserThirdCallWaitsThenBusy() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofMillis(50)));

        assertThatThrownBy(() -> limiter.run(
                        LlmFeature.WEEKLY_SUMMARY,
                        ALICE,
                        () -> limiter.run(
                                LlmFeature.RECOMMENDATION,
                                ALICE,
                                () -> limiter.run(LlmFeature.SEARCH_INTENT, ALICE, () -> "third"))))
                .isInstanceOfSatisfying(
                        LlmCallException.class,
                        e -> assertThat(e.getErrorCode()).isEqualTo(ErrorCode.LLM_BUSY));
    }

    @Test
    @DisplayName("한 사용자가 두 자리를 쥐어도 다른 사용자는 남은 자리로 들어간다")
    void otherUserUsesRemainingPermits() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofMillis(50)));

        String result = limiter.run(
                LlmFeature.WEEKLY_SUMMARY,
                ALICE,
                () -> limiter.run(
                        LlmFeature.RECOMMENDATION,
                        ALICE,
                        () -> limiter.run(LlmFeature.SEARCH_INTENT, BOB, () -> "bob")));

        assertThat(result).isEqualTo("bob");
    }

    @Test
    @DisplayName("사용자가 없는 호출은 사용자 상한을 보지 않고 전체 상한만 본다")
    void callsWithoutUserSkipUserLimit() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofMillis(50)));

        String result = limiter.run(
                LlmFeature.WEEKLY_SUMMARY,
                null,
                () -> limiter.run(
                        LlmFeature.RECOMMENDATION,
                        null,
                        () -> limiter.run(LlmFeature.SEARCH_INTENT, null, () -> "system")));

        assertThat(result).isEqualTo("system");
    }

    @Test
    @DisplayName("호출이 실패해도 사용자 자리를 돌려줘 같은 사용자가 다시 두 자리를 쓴다")
    void userPermitReleasedAfterFailure() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofMillis(50)));
        for (int i = 0; i < 3; i++) {
            assertThatThrownBy(() -> limiter.run(LlmFeature.SEARCH_INTENT, ALICE, () -> {
                        throw new IllegalStateException("boom");
                    }))
                    .isInstanceOf(IllegalStateException.class);
        }

        String result = limiter.run(
                LlmFeature.WEEKLY_SUMMARY, ALICE, () -> limiter.run(LlmFeature.RECOMMENDATION, ALICE, () -> "ok"));

        assertThat(result).isEqualTo("ok");
    }

    private static List<Future<String>> holdTwo(
            LlmConcurrencyLimiter limiter, ExecutorService pool, CountDownLatch held, CountDownLatch release) {
        List<Future<String>> holders = new ArrayList<>();
        for (int i = 0; i < 2; i++) {
            holders.add(pool.submit(() -> limiter.run(LlmFeature.WEEKLY_SUMMARY, ALICE, () -> {
                held.countDown();
                try {
                    release.await(5, TimeUnit.SECONDS);
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                }
                return "held";
            })));
        }
        return holders;
    }

    @Test
    @DisplayName("같은 사용자의 자리가 차 있어도 대기 시간 안에 자리가 나면 들어간다")
    void waitingCallEntersWhenUserPermitFrees() throws Exception {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofSeconds(3)));
        ExecutorService pool = Executors.newFixedThreadPool(3);
        CountDownLatch held = new CountDownLatch(2);
        CountDownLatch release = new CountDownLatch(1);
        try {
            holdTwo(limiter, pool, held, release);
            held.await(2, TimeUnit.SECONDS);
            pool.submit(() -> {
                Thread.sleep(100);
                release.countDown();
                return null;
            });

            assertThat(limiter.run(LlmFeature.SEARCH_INTENT, ALICE, () -> "entered"))
                    .isEqualTo("entered");
        } finally {
            release.countDown();
            pool.shutdownNow();
        }
    }

    @Test
    @DisplayName("같은 사용자를 기다리는 호출이 이미 상한만큼 있으면 더 기다리지 않고 바로 LLM_BUSY로 끝낸다")
    void rejectsImmediatelyWhenUserQueueIsFull() throws Exception {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofSeconds(3)));
        ExecutorService pool = Executors.newFixedThreadPool(4);
        CountDownLatch held = new CountDownLatch(2);
        CountDownLatch release = new CountDownLatch(1);
        try {
            holdTwo(limiter, pool, held, release);
            held.await(2, TimeUnit.SECONDS);
            for (int i = 0; i < 2; i++) {
                pool.submit(() -> limiter.run(LlmFeature.WEEKLY_SUMMARY, ALICE, () -> "waiter"));
            }
            Thread.sleep(200);
            long startedAt = System.nanoTime();

            assertThatThrownBy(() -> limiter.run(LlmFeature.WEEKLY_SUMMARY, ALICE, () -> "third waiter"))
                    .isInstanceOf(LlmUserBusyException.class);
            assertThat((System.nanoTime() - startedAt) / 1_000_000).isLessThan(1_000);
        } finally {
            release.countDown();
            pool.shutdownNow();
        }
    }

    @Test
    @DisplayName("사용자 자리를 얻고 전체 자리에서 실패해도 사용자 자리를 돌려준다")
    void userPermitReleasedWhenGlobalPermitFails() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(1, Duration.ofMillis(50)));

        assertThatThrownBy(() -> limiter.run(
                        LlmFeature.WEEKLY_SUMMARY, ALICE, () -> limiter.run(LlmFeature.WEEKLY_SUMMARY, BOB, () -> "x")))
                .isInstanceOf(LlmCallException.class);

        assertThat(limiter.run(LlmFeature.SEARCH_INTENT, BOB, () -> "bob")).isEqualTo("bob");
        assertThat(limiter.run(LlmFeature.SEARCH_INTENT, BOB, () -> "again")).isEqualTo("again");
    }
}
