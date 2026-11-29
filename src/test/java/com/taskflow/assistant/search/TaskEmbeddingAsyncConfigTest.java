package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThatCode;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.scheduling.concurrent.ThreadPoolTaskExecutor;

class TaskEmbeddingAsyncConfigTest {

    @Test
    @DisplayName("임베딩 대기열이 가득 차도 작업을 맡기는 쪽에 예외를 던지지 않는다")
    void overflowDoesNotThrowToCaller() {
        ThreadPoolTaskExecutor executor = new TaskEmbeddingAsyncConfig().taskEmbeddingExecutor();
        executor.initialize();
        CountDownLatch release = new CountDownLatch(1);
        try {
            assertThatCode(() -> {
                        for (int i = 0; i < 200; i++) {
                            executor.execute(() -> await(release));
                        }
                    })
                    .doesNotThrowAnyException();
        } finally {
            release.countDown();
            executor.shutdown();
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
