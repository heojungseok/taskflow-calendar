package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyList;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.verify;
import static org.mockito.Mockito.when;

import com.taskflow.identity.user.UserRepository;
import com.taskflow.observability.TaskFlowMetrics;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskRepository;
import io.micrometer.core.instrument.simple.SimpleMeterRegistry;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.mockito.ArgumentCaptor;
import org.springframework.ai.embedding.Embedding;
import org.springframework.ai.embedding.EmbeddingModel;
import org.springframework.ai.embedding.EmbeddingRequest;
import org.springframework.ai.embedding.EmbeddingResponse;
import org.springframework.context.ApplicationEventPublisher;
import org.springframework.test.util.ReflectionTestUtils;
import org.springframework.transaction.support.TransactionCallback;
import org.springframework.transaction.support.TransactionTemplate;

class TaskSearchEmbeddingPrefixTest {

    private final EmbeddingModel embeddingModel = mock(EmbeddingModel.class);
    private final TaskSearchEmbeddingStore store = mock(TaskSearchEmbeddingStore.class);
    private final TaskRepository tasks = mock(TaskRepository.class);
    private final UserRepository users = mock(UserRepository.class);
    private final TransactionTemplate transactions = mock(TransactionTemplate.class);
    private final TaskSearchEmbeddingService service = new TaskSearchEmbeddingService(
            new SearchProperties(),
            store,
            tasks,
            users,
            new TaskFlowMetrics(new SimpleMeterRegistry()),
            embeddingModel,
            transactions,
            mock(ApplicationEventPublisher.class));

    private void respondWithVectors(int count) {
        List<Embedding> embeddings = new ArrayList<>();
        for (int i = 0; i < count; i++) {
            embeddings.add(new Embedding(new float[768], i));
        }
        when(embeddingModel.call(any(EmbeddingRequest.class))).thenReturn(new EmbeddingResponse(embeddings));
        when(store.isAvailable()).thenReturn(true);
    }

    @Test
    @DisplayName("검색어는 검색어 접두어와 원문을 이어 임베딩한다")
    void queryGetsSearchPrefix() {
        respondWithVectors(1);

        service.embedQuery("다음 주 회의");

        ArgumentCaptor<EmbeddingRequest> request = ArgumentCaptor.forClass(EmbeddingRequest.class);
        verify(embeddingModel).call(request.capture());
        assertThat(request.getValue().getInstructions()).containsExactly("task: search result | query: 다음 주 회의");
    }

    @Test
    @DisplayName("Task 문서는 문서 접두어와 원문을 이어 임베딩하고 저장하는 원문에는 접두어를 붙이지 않는다")
    void documentGetsDocumentPrefix() {
        respondWithVectors(1);
        Task task = Task.createTask(Project.of("프로젝트", 1L), "제목", null, null, null, null, false);
        ReflectionTestUtils.setField(task, "id", 7L);
        when(transactions.execute(any())).thenAnswer(invocation -> {
            TransactionCallback<?> callback = invocation.getArgument(0);
            return callback.doInTransaction(null);
        });
        when(tasks.findAllByIdInAndDeletedFalse(anyList())).thenReturn(List.of(task));
        when(users.findAllById(any())).thenReturn(List.of());
        when(store.findHashesByTaskIds(any())).thenReturn(Map.of());

        service.refreshTasks(List.of(7L));

        ArgumentCaptor<EmbeddingRequest> request = ArgumentCaptor.forClass(EmbeddingRequest.class);
        verify(embeddingModel).call(request.capture());
        assertThat(request.getValue().getInstructions().get(0))
                .startsWith("title: none | text: ")
                .contains("제목");
        ArgumentCaptor<String> stored = ArgumentCaptor.forClass(String.class);
        verify(store).upsert(any(), stored.capture(), any(), anyList());
        assertThat(stored.getValue()).doesNotContain("title: none");
    }
}
