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
        acquire(userSemaphore, startedAt, deadline);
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

    private static void acquire(Semaphore permits, long startedAt, long deadline) {
        if (permits == null) {
            return;
        }
        try {
            if (permits.tryAcquire(Math.max(0, deadline - System.nanoTime()), TimeUnit.NANOSECONDS)) {
                return;
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        long waitedMs = (System.nanoTime() - startedAt) / 1_000_000;
        throw new LlmCallException(ErrorCode.LLM_BUSY, "LLM concurrency limit reached", SERVICE_UNAVAILABLE, waitedMs);
    }
}
