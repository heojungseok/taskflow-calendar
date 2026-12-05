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
    private final Map<Long, Semaphore> userSemaphores = new ConcurrentHashMap<>();
    private final LlmLimitProperties properties;

    public LlmConcurrencyLimiter(LlmLimitProperties properties) {
        this.properties = properties;
        this.semaphore = new Semaphore(properties.concurrency(), true);
    }

    public <T> T run(LlmFeature feature, Long userId, Supplier<T> call) {
        long startedAt = System.nanoTime();
        long deadline = startedAt + properties.waitFor(feature).toNanos();
        Semaphore userSemaphore = userId == null ? null : userSemaphore(userId);
        acquireUser(userSemaphore, startedAt, deadline);
        try {
            acquire(semaphore, startedAt, deadline);
            try {
                return call.get();
            } finally {
                semaphore.release();
            }
        } finally {
            if (userSemaphore != null) {
                userSemaphore.release();
            }
        }
    }

    private Semaphore userSemaphore(Long userId) {
        return userSemaphores.computeIfAbsent(userId, id -> new Semaphore(properties.userConcurrency(), true));
    }

    private void acquireUser(Semaphore permits, long startedAt, long deadline) {
        if (permits == null) {
            return;
        }
        boolean queueFull = permits.availablePermits() == 0 && permits.getQueueLength() >= properties.userConcurrency();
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
