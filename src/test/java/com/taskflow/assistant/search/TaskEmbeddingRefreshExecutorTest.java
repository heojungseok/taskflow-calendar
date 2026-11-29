package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatCode;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

class TaskEmbeddingRefreshExecutorTest {

    private final TaskEmbeddingRefreshExecutor executor = new TaskEmbeddingRefreshExecutor();

    @Test
    @DisplayName("대기열 상한을 넘긴 작업은 예외 없이 버려지고 상한 안의 작업만 실행된다")
    void overflowIsDroppedWithoutException() throws Exception {
        CountDownLatch started = new CountDownLatch(1);
        CountDownLatch release = new CountDownLatch(1);
        AtomicInteger executed = new AtomicInteger();
        try {
            executor.submit(() -> {
                started.countDown();
                await(release);
                executed.incrementAndGet();
            });
            assertThat(started.await(5, TimeUnit.SECONDS)).isTrue();

            assertThatCode(() -> {
                        for (int i = 0; i < TaskEmbeddingRefreshExecutor.QUEUE_CAPACITY + 50; i++) {
                            executor.submit(executed::incrementAndGet);
                        }
                    })
                    .doesNotThrowAnyException();
        } finally {
            release.countDown();
        }

        waitUntil(() -> executed.get() == TaskEmbeddingRefreshExecutor.QUEUE_CAPACITY + 1);
        Thread.sleep(200);
        assertThat(executed.get()).isEqualTo(TaskEmbeddingRefreshExecutor.QUEUE_CAPACITY + 1);
        executor.shutdown();
    }

    @Test
    @DisplayName("작업은 전용 스레드에서 돌고 작업이 던진 예외는 다음 작업을 막지 않는다")
    void runsOnDedicatedThreadAndSurvivesFailure() throws Exception {
        AtomicReference<String> threadName = new AtomicReference<>();
        CountDownLatch done = new CountDownLatch(1);

        executor.submit(() -> {
            throw new IllegalStateException("boom");
        });
        executor.submit(() -> {
            threadName.set(Thread.currentThread().getName());
            done.countDown();
        });

        assertThat(done.await(5, TimeUnit.SECONDS)).isTrue();
        assertThat(threadName.get()).isEqualTo(TaskEmbeddingRefreshExecutor.THREAD_NAME);
        executor.shutdown();
    }

    private static void waitUntil(java.util.function.BooleanSupplier condition) throws InterruptedException {
        long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(5);
        while (!condition.getAsBoolean() && System.nanoTime() < deadline) {
            Thread.sleep(10);
        }
    }

    private static void await(CountDownLatch latch) {
        try {
            latch.await(5, TimeUnit.SECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }
}
