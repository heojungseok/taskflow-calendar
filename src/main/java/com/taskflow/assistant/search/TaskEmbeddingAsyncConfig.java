package com.taskflow.assistant.search;

import java.util.concurrent.ThreadPoolExecutor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import org.springframework.scheduling.annotation.EnableAsync;
import org.springframework.scheduling.concurrent.ThreadPoolTaskExecutor;

@Slf4j
@Configuration
@EnableAsync
public class TaskEmbeddingAsyncConfig {

    private static final int QUEUE_CAPACITY = 100;

    @Bean(name = "taskEmbeddingExecutor")
    public ThreadPoolTaskExecutor taskEmbeddingExecutor() {
        ThreadPoolTaskExecutor executor = new ThreadPoolTaskExecutor();
        executor.setCorePoolSize(1);
        executor.setMaxPoolSize(1);
        executor.setQueueCapacity(QUEUE_CAPACITY);
        executor.setThreadNamePrefix("task-embedding-");
        executor.setRejectedExecutionHandler(this::discard);
        return executor;
    }

    private void discard(Runnable task, ThreadPoolExecutor executor) {
        log.warn("임베딩 갱신 대기열이 가득 차 작업을 버렸다");
    }
}
