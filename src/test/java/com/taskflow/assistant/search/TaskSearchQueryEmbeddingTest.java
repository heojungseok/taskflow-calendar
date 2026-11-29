package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyString;
import static org.mockito.BDDMockito.given;
import static org.springframework.security.test.web.servlet.request.SecurityMockMvcRequestPostProcessors.csrf;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

import com.taskflow.identity.web.SessionCookieService;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.task.Task;
import jakarta.servlet.http.Cookie;
import java.time.LocalDateTime;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;
import javax.sql.DataSource;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.ai.embedding.EmbeddingRequest;
import org.springframework.ai.embedding.EmbeddingResponse;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.http.MediaType;
import org.springframework.transaction.support.TransactionSynchronizationManager;

class TaskSearchQueryEmbeddingTest extends EmbeddingFlowTestSupport {

    private static final String QUERY = "배포 점검";

    @Autowired
    private DataSource dataSource;

    private final List<EmbeddingCall> calls = new CopyOnWriteArrayList<>();

    @Test
    @DisplayName("검색 요청은 검색어 원문만 트랜잭션 밖에서 임베딩하고, 바뀐 Task 임베딩은 다른 스레드로 넘긴다")
    void searchEmbedsOnlyRawQueryOutsideTransaction() throws Exception {
        saveUser("search-embed");
        Project project = projectRepository.saveAndFlush(Project.of("검색 임베딩", user.getId()));
        taskRepository.saveAndFlush(Task.createTask(project, "배포 점검", "체크리스트", null, null, LocalDateTime.now(), false));
        given(taskSearchIntentParser.parse(anyString()))
                .willAnswer(invocation -> SearchIntentNormalizer.localIntent(invocation.getArgument(0)));
        given(embeddingModel.call(any())).willAnswer(invocation -> record(invocation.getArgument(0)));
        Thread requestThread = Thread.currentThread();

        search();

        waitUntil(() -> calls.stream().anyMatch(call -> call.thread() != requestThread));
        List<EmbeddingCall> requestCalls =
                calls.stream().filter(call -> call.thread() == requestThread).toList();
        assertThat(requestCalls).singleElement().satisfies(call -> {
            assertThat(call.inputs()).containsExactly("task: search result | query: " + QUERY);
            assertThat(call.transactionActive()).isFalse();
            assertThat(call.connectionBound()).isFalse();
        });
        assertThat(calls.stream().filter(call -> call.thread() != requestThread))
                .anySatisfy(call -> assertThat(call.inputs()).anyMatch(input -> input.contains("체크리스트")));
    }

    private static void waitUntil(BooleanSupplier condition) throws InterruptedException {
        long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(5);
        while (!condition.getAsBoolean() && System.nanoTime() < deadline) {
            Thread.sleep(10);
        }
    }

    private EmbeddingResponse record(EmbeddingRequest request) {
        calls.add(new EmbeddingCall(
                Thread.currentThread(),
                List.copyOf(request.getInstructions()),
                TransactionSynchronizationManager.isActualTransactionActive(),
                TransactionSynchronizationManager.getResource(dataSource) != null));
        return vectorsFor(request);
    }

    private void search() throws Exception {
        String token = token();
        mvc.perform(post("/api/search/tasks")
                        .with(csrf())
                        .cookie(new Cookie(SessionCookieService.SESSION_COOKIE, token))
                        .contentType(MediaType.APPLICATION_JSON)
                        .content("{\"query\":\"" + QUERY + "\"}"))
                .andExpect(status().isOk());
    }

    private record EmbeddingCall(
            Thread thread, List<String> inputs, boolean transactionActive, boolean connectionBound) {}
}
