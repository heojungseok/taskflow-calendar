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
        return new LlmLimitProperties(20, 4, Map.of(), concurrency, wait, wait, 2, LlmLimitProperties.Demo.defaults());
    }

    @Test
    @DisplayName("동시 호출 상한이 차 있으면 대기 시간 뒤 LLM_BUSY(503, 일시적 실패)로 끝낸다")
    void rejectsWhenAllPermitsAreHeldPastWait() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(1, Duration.ofMillis(50)));

        assertThatThrownBy(() -> limiter.run(
                        LlmFeature.WEEKLY_SUMMARY,
                        ALICE,
                        LlmTier.GOOGLE,
                        () -> limiter.run(LlmFeature.WEEKLY_SUMMARY, BOB, LlmTier.GOOGLE, () -> "inner")))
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

        assertThatThrownBy(() -> limiter.run(LlmFeature.SEARCH_INTENT, ALICE, LlmTier.GOOGLE, () -> {
                    throw new IllegalStateException("boom");
                }))
                .isInstanceOf(IllegalStateException.class);

        assertThat(limiter.run(LlmFeature.SEARCH_INTENT, ALICE, LlmTier.GOOGLE, () -> "again"))
                .isEqualTo("again");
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
                        LlmTier.GOOGLE,
                        () -> limiter.run(
                                LlmFeature.RECOMMENDATION,
                                ALICE,
                                LlmTier.GOOGLE,
                                () -> limiter.run(LlmFeature.SEARCH_INTENT, ALICE, LlmTier.GOOGLE, () -> "third"))))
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
                LlmTier.GOOGLE,
                () -> limiter.run(
                        LlmFeature.RECOMMENDATION,
                        ALICE,
                        LlmTier.GOOGLE,
                        () -> limiter.run(LlmFeature.SEARCH_INTENT, BOB, LlmTier.GOOGLE, () -> "bob")));

        assertThat(result).isEqualTo("bob");
    }

    @Test
    @DisplayName("사용자가 없는 호출은 사용자 상한을 보지 않고 전체 상한만 본다")
    void callsWithoutUserSkipUserLimit() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofMillis(50)));

        String result = limiter.run(
                LlmFeature.WEEKLY_SUMMARY,
                null,
                LlmTier.GOOGLE,
                () -> limiter.run(
                        LlmFeature.RECOMMENDATION,
                        null,
                        LlmTier.GOOGLE,
                        () -> limiter.run(LlmFeature.SEARCH_INTENT, null, LlmTier.GOOGLE, () -> "system")));

        assertThat(result).isEqualTo("system");
    }

    @Test
    @DisplayName("호출이 실패해도 사용자 자리를 돌려줘 같은 사용자가 다시 두 자리를 쓴다")
    void userPermitReleasedAfterFailure() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofMillis(50)));
        for (int i = 0; i < 3; i++) {
            assertThatThrownBy(() -> limiter.run(LlmFeature.SEARCH_INTENT, ALICE, LlmTier.GOOGLE, () -> {
                        throw new IllegalStateException("boom");
                    }))
                    .isInstanceOf(IllegalStateException.class);
        }

        String result = limiter.run(
                LlmFeature.WEEKLY_SUMMARY,
                ALICE,
                LlmTier.GOOGLE,
                () -> limiter.run(LlmFeature.RECOMMENDATION, ALICE, LlmTier.GOOGLE, () -> "ok"));

        assertThat(result).isEqualTo("ok");
    }

    @Test
    @DisplayName("DEMO 호출은 전체 자리가 남아도 DEMO 몫 2자리를 넘으면 LLM_BUSY로 끝난다")
    void demoCallsAreCappedAtDemoSeats() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofMillis(50)));

        assertThatThrownBy(() -> limiter.run(
                        LlmFeature.WEEKLY_SUMMARY,
                        1L,
                        LlmTier.DEMO,
                        () -> limiter.run(
                                LlmFeature.RECOMMENDATION,
                                2L,
                                LlmTier.DEMO,
                                () -> limiter.run(LlmFeature.SEARCH_INTENT, 3L, LlmTier.DEMO, () -> "third"))))
                .isInstanceOfSatisfying(LlmCallException.class, e -> {
                    assertThat(e.getErrorCode()).isEqualTo(ErrorCode.LLM_BUSY);
                    assertThat(e).isNotInstanceOf(LlmUserBusyException.class);
                });
    }

    @Test
    @DisplayName("DEMO 호출은 자리가 없으면 대기 시간을 기다리지 않고 바로 LLM_BUSY로 끝난다")
    void demoCallsDoNotWaitForSeats() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofSeconds(3)));
        long[] elapsedMs = new long[1];

        assertThatThrownBy(() -> limiter.run(
                        LlmFeature.WEEKLY_SUMMARY,
                        1L,
                        LlmTier.DEMO,
                        () -> limiter.run(LlmFeature.RECOMMENDATION, 2L, LlmTier.DEMO, () -> {
                            long startedAt = System.nanoTime();
                            try {
                                return limiter.run(LlmFeature.SEARCH_INTENT, 3L, LlmTier.DEMO, () -> "third");
                            } finally {
                                elapsedMs[0] = (System.nanoTime() - startedAt) / 1_000_000;
                            }
                        })))
                .isInstanceOf(LlmCallException.class);

        assertThat(elapsedMs[0]).isLessThan(500);
    }

    @Test
    @DisplayName("같은 DEMO 사용자의 세 번째 동시 호출도 기다리지 않고 바로 LlmUserBusyException으로 끝난다")
    void demoUserCallsDoNotWaitForUserSeats() {
        LlmLimitProperties oneAtATime = new LlmLimitProperties(
                20,
                4,
                Map.of(),
                4,
                Duration.ofSeconds(3),
                Duration.ofSeconds(3),
                2,
                new LlmLimitProperties.Demo(12, 1, 1, 2));
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(oneAtATime);
        long[] elapsedMs = new long[1];

        assertThatThrownBy(() -> limiter.run(LlmFeature.WEEKLY_SUMMARY, ALICE, LlmTier.DEMO, () -> {
                    long startedAt = System.nanoTime();
                    try {
                        return limiter.run(LlmFeature.RECOMMENDATION, ALICE, LlmTier.DEMO, () -> "second");
                    } finally {
                        elapsedMs[0] = (System.nanoTime() - startedAt) / 1_000_000;
                    }
                }))
                .isInstanceOf(LlmUserBusyException.class);

        assertThat(elapsedMs[0]).isLessThan(500);
    }

    @Test
    @DisplayName("DEMO 호출이 몰려 거절되는 동안에도 Google 호출 2개는 남은 자리로 들어간다")
    void googleSeatsSurviveDemoPressure() {
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(properties(4, Duration.ofMillis(50)));
        List<String> results = new ArrayList<>();

        limiter.run(
                LlmFeature.WEEKLY_SUMMARY,
                1L,
                LlmTier.DEMO,
                () -> limiter.run(LlmFeature.RECOMMENDATION, 2L, LlmTier.DEMO, () -> {
                    for (long demoUser = 3L; demoUser <= 5L; demoUser++) {
                        long user = demoUser;
                        assertThatThrownBy(() -> limiter.run(LlmFeature.SEARCH_INTENT, user, LlmTier.DEMO, () -> "x"))
                                .isInstanceOf(LlmCallException.class);
                    }
                    results.add(limiter.run(
                            LlmFeature.SEARCH_INTENT,
                            ALICE,
                            LlmTier.GOOGLE,
                            () -> limiter.run(LlmFeature.SEARCH_INTENT, BOB, LlmTier.GOOGLE, () -> "google")));
                    return "held";
                }));

        assertThat(results).containsExactly("google");
    }

    @Test
    @DisplayName("DEMO 사용자는 DEMO 사용자별 상한을 넘기면 Google 상한과 상관없이 LlmUserBusyException이다")
    void demoUserUsesDemoUserLimit() {
        LlmLimitProperties base = properties(4, Duration.ofMillis(50));
        LlmLimitProperties oneAtATime = new LlmLimitProperties(
                20,
                4,
                Map.of(),
                4,
                Duration.ofMillis(50),
                Duration.ofMillis(50),
                base.userConcurrency(),
                new LlmLimitProperties.Demo(12, 1, 1, 2));
        LlmConcurrencyLimiter limiter = new LlmConcurrencyLimiter(oneAtATime);

        assertThatThrownBy(() -> limiter.run(
                        LlmFeature.WEEKLY_SUMMARY,
                        ALICE,
                        LlmTier.DEMO,
                        () -> limiter.run(LlmFeature.RECOMMENDATION, ALICE, LlmTier.DEMO, () -> "second")))
                .isInstanceOf(LlmUserBusyException.class);
    }

    private static List<Future<String>> holdTwo(
            LlmConcurrencyLimiter limiter, ExecutorService pool, CountDownLatch held, CountDownLatch release) {
        List<Future<String>> holders = new ArrayList<>();
        for (int i = 0; i < 2; i++) {
            holders.add(pool.submit(() -> limiter.run(LlmFeature.WEEKLY_SUMMARY, ALICE, LlmTier.GOOGLE, () -> {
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

            assertThat(limiter.run(LlmFeature.SEARCH_INTENT, ALICE, LlmTier.GOOGLE, () -> "entered"))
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
                pool.submit(() -> limiter.run(LlmFeature.WEEKLY_SUMMARY, ALICE, LlmTier.GOOGLE, () -> "waiter"));
            }
            Thread.sleep(200);
            long startedAt = System.nanoTime();

            assertThatThrownBy(
                            () -> limiter.run(LlmFeature.WEEKLY_SUMMARY, ALICE, LlmTier.GOOGLE, () -> "third waiter"))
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
                        LlmFeature.WEEKLY_SUMMARY,
                        ALICE,
                        LlmTier.GOOGLE,
                        () -> limiter.run(LlmFeature.WEEKLY_SUMMARY, BOB, LlmTier.GOOGLE, () -> "x")))
                .isInstanceOf(LlmCallException.class);

        assertThat(limiter.run(LlmFeature.SEARCH_INTENT, BOB, LlmTier.GOOGLE, () -> "bob"))
                .isEqualTo("bob");
        assertThat(limiter.run(LlmFeature.SEARCH_INTENT, BOB, LlmTier.GOOGLE, () -> "again"))
                .isEqualTo("again");
    }
}
