package com.taskflow.assistant.search;

import com.taskflow.planning.task.TaskChangedEvent;
import java.util.List;
import lombok.RequiredArgsConstructor;
import org.springframework.context.event.EventListener;
import org.springframework.scheduling.annotation.Async;
import org.springframework.stereotype.Component;
import org.springframework.transaction.event.TransactionPhase;
import org.springframework.transaction.event.TransactionalEventListener;

@Component
@RequiredArgsConstructor
public class TaskSearchEmbeddingSyncListener {

    private final TaskSearchEmbeddingService taskSearchEmbeddingService;

    @Async("taskEmbeddingExecutor")
    @TransactionalEventListener(phase = TransactionPhase.AFTER_COMMIT)
    public void on(TaskChangedEvent event) {
        if (event.type() == TaskChangedEvent.Type.DELETED) {
            taskSearchEmbeddingService.deleteTask(event.taskId());
        } else {
            taskSearchEmbeddingService.refreshTasks(List.of(event.taskId()));
        }
    }

    @Async("taskEmbeddingExecutor")
    @EventListener
    public void on(TaskEmbeddingRefreshRequested event) {
        taskSearchEmbeddingService.refreshTasks(event.taskIds());
    }
}
