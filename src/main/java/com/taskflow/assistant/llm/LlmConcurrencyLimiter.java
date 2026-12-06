package com.taskflow.assistant.llm;

import com.taskflow.common.ErrorCode;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;
import java.util.function.Supplier;
import org.springframework.stereotype.Component;

@Component
public class LlmConcurrencyLimiter {

    private static final int SERVICE_UNAVAILABLE = 503;

    private final Semaphore semaphore;
    private final Semaphore demoSemaphore;
    private final Map<Long, Semaphore> userSemaphores = new ConcurrentHashMap<>();
    private final LlmLimitProperties properties;

    public LlmConcurrencyLimiter(LlmLimitProperties properties) {
        this.properties = properties;
        this.semaphore = new Semaphore(properties.concurrency(), true);
        this.demoSemaphore = new Semaphore(properties.demo().concurrency(), true);
    }

    public <T> T run(LlmFeature feature, Long userId, LlmTier tier, Supplier<T> call) {
        long startedAt = System.nanoTime();
        long deadline = tier == LlmTier.DEMO
                ? startedAt
                : startedAt + properties.waitFor(feature).toNanos();
        Semaphore userSemaphore = userId == null ? null : userSemaphore(userId, tier);
        acquireUser(userSemaphore, tier, startedAt, deadline);
        try {
            return runWithSeats(tier, startedAt, deadline, call);
        } finally {
            if (userSemaphore != null) {
                userSemaphore.release();
            }
        }
    }

    private <T> T runWithSeats(LlmTier tier, long startedAt, long deadline, Supplier<T> call) {
        if (tier != LlmTier.DEMO) {
            return runWithSeat(semaphore, startedAt, deadline, call);
        }
        return runWithSeat(demoSemaphore, startedAt, deadline, () -> runWithSeat(semaphore, startedAt, deadline, call));
    }

    private static <T> T runWithSeat(Semaphore seats, long startedAt, long deadline, Supplier<T> call) {
        acquire(seats, startedAt, deadline);
        try {
            return call.get();
        } finally {
            seats.release();
        }
    }

    private Semaphore userSemaphore(Long userId, LlmTier tier) {
        return userSemaphores.computeIfAbsent(userId, id -> new Semaphore(properties.userConcurrencyOf(tier), true));
    }

    private void acquireUser(Semaphore permits, LlmTier tier, long startedAt, long deadline) {
        if (permits == null) {
            return;
        }
        boolean queueFull =
                permits.availablePermits() == 0 && permits.getQueueLength() >= properties.userConcurrencyOf(tier);
        if (queueFull || !tryAcquire(permits, deadline)) {
            throw new LlmUserBusyException(elapsedMs(startedAt));
        }
    }

    private static void acquire(Semaphore permits, long startedAt, long deadline) {
        if (!tryAcquire(permits, deadline)) {
            throw new LlmCallException(
                    ErrorCode.LLM_BUSY, "LLM concurrency limit reached", SERVICE_UNAVAILABLE, elapsedMs(startedAt));
        }
    }

    private static boolean tryAcquire(Semaphore permits, long deadline) {
        try {
            return permits.tryAcquire(Math.max(0, deadline - System.nanoTime()), TimeUnit.NANOSECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return false;
        }
    }

    private static long elapsedMs(long startedAt) {
        return (System.nanoTime() - startedAt) / 1_000_000;
    }
}
