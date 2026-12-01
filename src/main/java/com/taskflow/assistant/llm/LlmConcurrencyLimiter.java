package com.taskflow.assistant.llm;

import com.taskflow.common.ErrorCode;
import java.time.Duration;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;
import java.util.function.Supplier;
import org.springframework.stereotype.Component;

@Component
public class LlmConcurrencyLimiter {

    private static final int SERVICE_UNAVAILABLE = 503;

    private final Semaphore semaphore;
    private final LlmLimitProperties properties;

    public LlmConcurrencyLimiter(LlmLimitProperties properties) {
        this.properties = properties;
        this.semaphore = new Semaphore(properties.concurrency(), true);
    }

    public <T> T run(LlmFeature feature, Supplier<T> call) {
        acquire(feature);
        try {
            return call.get();
        } finally {
            semaphore.release();
        }
    }

    private void acquire(LlmFeature feature) {
        Duration wait = properties.waitFor(feature);
        long startedAt = System.nanoTime();
        try {
            if (semaphore.tryAcquire(wait.toMillis(), TimeUnit.MILLISECONDS)) {
                return;
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        long waitedMs = (System.nanoTime() - startedAt) / 1_000_000;
        throw new LlmCallException(ErrorCode.LLM_BUSY, "LLM concurrency limit reached", SERVICE_UNAVAILABLE, waitedMs);
    }
}
