package com.taskflow.assistant.search;

import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyString;
import static org.mockito.BDDMockito.given;
import static org.springframework.security.test.web.servlet.request.SecurityMockMvcRequestPostProcessors.csrf;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.jsonPath;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

import com.taskflow.identity.web.SessionCookieService;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.task.Task;
import jakarta.servlet.http.Cookie;
import java.time.LocalDateTime;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.http.MediaType;
import org.springframework.web.client.ResourceAccessException;

class TaskSearchEmbeddingUnavailableTest extends EmbeddingFlowTestSupport {

    @Test
    @DisplayName("Ollama 임베딩 호출이 연결 실패해도 검색은 200이고 semanticStatus는 UNAVAILABLE이다")
    void searchStaysOkWhenEmbeddingFails() throws Exception {
        saveUser("search-embed-down");
        Project project = projectRepository.saveAndFlush(Project.of("임베딩 장애", user.getId()));
        taskRepository.saveAndFlush(Task.createTask(project, "배포 점검", "체크리스트", null, null, LocalDateTime.now(), false));
        given(taskSearchIntentParser.parse(anyString()))
                .willAnswer(invocation -> SearchIntentNormalizer.localIntent(invocation.getArgument(0)));
        given(embeddingModel.call(any())).willThrow(new ResourceAccessException("refused"));

        mvc.perform(post("/api/search/tasks")
                        .with(csrf())
                        .cookie(new Cookie(SessionCookieService.SESSION_COOKIE, token()))
                        .contentType(MediaType.APPLICATION_JSON)
                        .content("{\"query\":\"배포 점검\"}"))
                .andExpect(status().isOk())
                .andExpect(jsonPath("$.data.semanticStatus").value("UNAVAILABLE"));
    }
}
