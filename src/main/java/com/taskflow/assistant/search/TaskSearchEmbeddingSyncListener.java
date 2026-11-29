package com.taskflow.assistant.search;

import com.taskflow.planning.task.TaskChangedEvent;
import java.util.List;
import lombok.RequiredArgsConstructor;
import org.springframework.context.event.EventListener;
import org.springframework.stereotype.Component;
import org.springframework.transaction.event.TransactionPhase;
import org.springframework.transaction.event.TransactionalEventListener;

@Component
@RequiredArgsConstructor
public class TaskSearchEmbeddingSyncListener {

    private final TaskSearchEmbeddingService taskSearchEmbeddingService;
    private final TaskEmbeddingRefreshExecutor refreshExecutor;

    @TransactionalEventListener(phase = TransactionPhase.AFTER_COMMIT)
    public void on(TaskChangedEvent event) {
        Long taskId = event.taskId();
        if (event.type() == TaskChangedEvent.Type.DELETED) {
            refreshExecutor.submit(() -> taskSearchEmbeddingService.deleteTask(taskId));
        } else {
            refreshExecutor.submit(() -> taskSearchEmbeddingService.refreshTasks(List.of(taskId)));
        }
    }

    @EventListener
    public void on(TaskEmbeddingRefreshRequested event) {
        List<Long> taskIds = event.taskIds();
        refreshExecutor.submit(() -> taskSearchEmbeddingService.refreshTasks(taskIds));
    }
}
