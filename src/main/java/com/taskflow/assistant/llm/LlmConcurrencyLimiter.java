package com.taskflow.assistant.llm;

import com.taskflow.common.ErrorCode;
import java.time.Duration;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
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

    public Permit acquire(LlmFeature feature) {
        Duration wait = properties.waitFor(feature);
        long startedAt = System.nanoTime();
        try {
            if (semaphore.tryAcquire(wait.toMillis(), TimeUnit.MILLISECONDS)) {
                return new Permit(semaphore);
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        throw busy((System.nanoTime() - startedAt) / 1_000_000);
    }

    private static LlmCallException busy(long waitedMs) {
        return new LlmCallException(ErrorCode.LLM_BUSY, "LLM concurrency limit reached", SERVICE_UNAVAILABLE, waitedMs);
    }

    public static final class Permit implements AutoCloseable {

        private final Semaphore semaphore;
        private final AtomicBoolean released = new AtomicBoolean();

        private Permit(Semaphore semaphore) {
            this.semaphore = semaphore;
        }

        @Override
        public void close() {
            if (released.compareAndSet(false, true)) {
                semaphore.release();
            }
        }
    }
}
