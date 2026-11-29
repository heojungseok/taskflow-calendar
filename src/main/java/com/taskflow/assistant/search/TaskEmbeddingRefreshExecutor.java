package com.taskflow.assistant.search;

import jakarta.annotation.PreDestroy;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.stereotype.Component;

@Component
public class TaskEmbeddingRefreshExecutor {

    private static final Logger log = LoggerFactory.getLogger(TaskEmbeddingRefreshExecutor.class);

    static final String THREAD_NAME = "task-embedding-refresh";
    static final int QUEUE_CAPACITY = 100;

    private final ThreadPoolExecutor executor = new ThreadPoolExecutor(
            1,
            1,
            0L,
            TimeUnit.MILLISECONDS,
            new ArrayBlockingQueue<>(QUEUE_CAPACITY),
            runnable -> {
                Thread thread = new Thread(runnable, THREAD_NAME);
                thread.setDaemon(true);
                return thread;
            },
            this::discard);

    public void submit(Runnable task) {
        executor.execute(() -> {
            try {
                task.run();
            } catch (RuntimeException e) {
                log.warn(
                        "Task embedding refresh failed. errorType={}",
                        e.getClass().getSimpleName());
            }
        });
    }

    @PreDestroy
    void shutdown() {
        executor.shutdown();
    }

    private void discard(Runnable task, ThreadPoolExecutor pool) {
        log.warn(
                "Task embedding refresh queue is full. Dropped one refresh. queueSize={}",
                pool.getQueue().size());
    }
}
