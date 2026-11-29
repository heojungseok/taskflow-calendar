package com.taskflow.assistant.search;

import static org.mockito.ArgumentMatchers.any;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.times;
import static org.mockito.Mockito.verify;

import com.taskflow.planning.project.Project;
import com.taskflow.planning.task.Task;
import java.time.LocalDateTime;
import java.util.List;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;

class TaskEmbeddingRefreshHashTest extends EmbeddingFlowTestSupport {

    @Autowired
    private TaskSearchEmbeddingService taskSearchEmbeddingService;

    @Test
    @DisplayName("같은 Task를 연달아 갱신해도 내용이 같으면 임베딩은 한 번만 호출한다")
    void secondRefreshWithSameContentSkipsEmbedding() {
        saveUser("embed-hash");
        Project project = projectRepository.saveAndFlush(Project.of("해시 재확인", user.getId()));
        Task task = taskRepository.saveAndFlush(
                Task.createTask(project, "배포 점검", "체크리스트", null, null, LocalDateTime.now(), false));
        given(embeddingModel.call(any())).willAnswer(invocation -> vectorsFor(invocation.getArgument(0)));

        taskSearchEmbeddingService.refreshTasks(List.of(task.getId()));
        taskSearchEmbeddingService.refreshTasks(List.of(task.getId()));

        verify(embeddingModel, times(1)).call(any());
    }
}
