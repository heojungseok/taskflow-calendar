package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.BDDMockito.given;

import com.taskflow.planning.project.Project;
import com.taskflow.planning.task.Task;
import jakarta.persistence.EntityManagerFactory;
import java.time.LocalDateTime;
import java.util.ArrayList;
import java.util.List;
import org.hibernate.SessionFactory;
import org.hibernate.stat.Statistics;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;

class TaskEmbeddingRefreshQueryCountTest extends EmbeddingFlowTestSupport {

    @Autowired
    private TaskSearchEmbeddingService taskSearchEmbeddingService;

    @Autowired
    private EntityManagerFactory entityManagerFactory;

    @Test
    @DisplayName("여러 Task를 한 번에 갱신해도 Task 수만큼 조회를 나눠 보내지 않는다")
    void refreshLoadsTasksInBulk() {
        saveUser("embed-bulk");
        List<Long> taskIds = new ArrayList<>();
        for (int p = 0; p < 3; p++) {
            Project project = projectRepository.saveAndFlush(Project.of("일괄 조회 " + p, user.getId()));
            for (int t = 0; t < 2; t++) {
                taskIds.add(taskRepository
                        .saveAndFlush(
                                Task.createTask(project, "작업 " + p + t, "설명", null, null, LocalDateTime.now(), false))
                        .getId());
            }
        }
        given(embeddingModel.call(any())).willAnswer(invocation -> vectorsFor(invocation.getArgument(0)));
        Statistics statistics =
                entityManagerFactory.unwrap(SessionFactory.class).getStatistics();
        statistics.setStatisticsEnabled(true);
        statistics.clear();

        try {
            taskSearchEmbeddingService.refreshTasks(taskIds);

            assertThat(statistics.getPrepareStatementCount()).isLessThanOrEqualTo(2);
        } finally {
            statistics.setStatisticsEnabled(false);
        }
    }
}
