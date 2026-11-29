package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.BDDMockito.given;

import com.taskflow.planning.project.Project;
import com.taskflow.planning.task.Task;
import jakarta.persistence.EntityManagerFactory;
import java.time.LocalDateTime;
import java.util.List;
import java.util.concurrent.atomic.AtomicReference;
import javax.sql.DataSource;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.transaction.support.TransactionSynchronizationManager;

class TaskEmbeddingRefreshOutsideTransactionTest extends EmbeddingFlowTestSupport {

    @Autowired
    private TaskSearchEmbeddingService taskSearchEmbeddingService;

    @Autowired
    private DataSource dataSource;

    @Autowired
    private EntityManagerFactory entityManagerFactory;

    private final AtomicReference<Boolean> transactionActive = new AtomicReference<>();
    private final AtomicReference<Object> boundConnection = new AtomicReference<>();
    private final AtomicReference<Object> boundEntityManager = new AtomicReference<>();

    @Test
    @DisplayName("Task 임베딩을 갱신하는 동안 트랜잭션도 DB 커넥션도 잡혀 있지 않다")
    void refreshCallsEmbeddingOutsideTransaction() {
        saveUser("embed-tx");
        Project project = projectRepository.saveAndFlush(Project.of("임베딩 트랜잭션", user.getId()));
        Task task = taskRepository.saveAndFlush(
                Task.createTask(project, "배포 점검", "체크리스트", null, null, LocalDateTime.now(), false));
        given(embeddingModel.call(any())).willAnswer(invocation -> {
            transactionActive.set(TransactionSynchronizationManager.isActualTransactionActive());
            boundConnection.set(TransactionSynchronizationManager.getResource(dataSource));
            boundEntityManager.set(TransactionSynchronizationManager.getResource(entityManagerFactory));
            return vectorsFor(invocation.getArgument(0));
        });

        taskSearchEmbeddingService.refreshTasks(List.of(task.getId()));

        assertThat(transactionActive.get()).isFalse();
        assertThat(boundConnection.get()).isNull();
        assertThat(boundEntityManager.get()).isNull();
    }
}
