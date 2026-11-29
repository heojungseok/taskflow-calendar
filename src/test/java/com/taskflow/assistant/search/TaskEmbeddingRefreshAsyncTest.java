package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.timeout;
import static org.mockito.Mockito.verify;
import static org.springframework.security.test.web.servlet.request.SecurityMockMvcRequestPostProcessors.csrf;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;

import com.taskflow.identity.web.SessionCookieService;
import com.taskflow.planning.project.Project;
import jakarta.servlet.http.Cookie;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.http.MediaType;

class TaskEmbeddingRefreshAsyncTest extends EmbeddingFlowTestSupport {

    private final CountDownLatch release = new CountDownLatch(1);

    @AfterEach
    void releaseEmbedding() {
        release.countDown();
    }

    @Test
    @DisplayName("Task 생성 요청은 임베딩 갱신이 끝나기를 기다리지 않는다")
    void taskCreationDoesNotWaitForEmbedding() throws Exception {
        saveUser("embed-async");
        Project project = projectRepository.saveAndFlush(Project.of("비동기 임베딩", user.getId()));
        given(embeddingModel.call(any())).willAnswer(invocation -> {
            release.await(10, TimeUnit.SECONDS);
            return vectorsFor(invocation.getArgument(0));
        });
        String token = token();

        int status =
                CompletableFuture.supplyAsync(() -> createTask(project, token)).get(5, TimeUnit.SECONDS);

        assertThat(status).isEqualTo(200);
        verify(embeddingModel, timeout(2_000)).call(any());
    }

    private int createTask(Project project, String token) {
        try {
            return mvc.perform(post("/api/projects/" + project.getId() + "/tasks")
                            .with(csrf())
                            .cookie(new Cookie(SessionCookieService.SESSION_COOKIE, token))
                            .contentType(MediaType.APPLICATION_JSON)
                            .content("{\"title\":\"배포 점검\",\"calendarSyncEnabled\":false}"))
                    .andReturn()
                    .getResponse()
                    .getStatus();
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
    }
}
