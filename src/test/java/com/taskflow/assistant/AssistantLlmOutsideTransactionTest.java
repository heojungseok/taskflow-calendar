package com.taskflow.assistant;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyInt;
import static org.mockito.BDDMockito.given;
import static org.springframework.security.test.web.servlet.request.SecurityMockMvcRequestPostProcessors.csrf;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.get;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

import com.taskflow.assistant.recommendation.generator.TaskRecommendationGenerationResult;
import com.taskflow.assistant.recommendation.generator.TaskRecommendationGenerator;
import com.taskflow.assistant.summary.dto.WeeklySummaryResult;
import com.taskflow.assistant.summary.dto.WeeklySummarySectionsResult;
import com.taskflow.assistant.summary.generator.WeeklySummaryGenerator;
import com.taskflow.identity.security.JwtTokenProvider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.identity.web.SessionCookieService;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.project.ProjectRepository;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskRepository;
import jakarta.persistence.EntityManagerFactory;
import jakarta.servlet.http.Cookie;
import java.time.LocalDateTime;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicReference;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.webmvc.test.autoconfigure.AutoConfigureMockMvc;
import org.springframework.test.context.bean.override.mockito.MockitoBean;
import org.springframework.test.web.servlet.MockMvc;
import org.springframework.test.web.servlet.request.MockHttpServletRequestBuilder;
import org.springframework.transaction.support.TransactionSynchronizationManager;

@SpringBootTest(properties = {"outbox.worker.enabled=false", "gemini.search.semantic-enabled=false"})
@AutoConfigureMockMvc
class AssistantLlmOutsideTransactionTest {

    @Autowired
    private MockMvc mvc;

    @Autowired
    private UserRepository userRepository;

    @Autowired
    private ProjectRepository projectRepository;

    @Autowired
    private TaskRepository taskRepository;

    @Autowired
    private JwtTokenProvider jwtTokenProvider;

    @Autowired
    private EntityManagerFactory entityManagerFactory;

    @MockitoBean
    private WeeklySummaryGenerator weeklySummaryGenerator;

    @MockitoBean
    private TaskRecommendationGenerator taskRecommendationGenerator;

    private final AtomicReference<Boolean> transactionActive = new AtomicReference<>();
    private final AtomicReference<Object> requestEntityManager = new AtomicReference<>();
    private User user;
    private Project project;
    private Task task;

    @BeforeEach
    void setUp() {
        user = userRepository.saveAndFlush(
                User.createGoogleUser("assistant-tx-" + UUID.randomUUID() + "@example.test", "Assistant Tx"));
        project = projectRepository.saveAndFlush(Project.of("트랜잭션 확인", user.getId()));
        task = taskRepository.saveAndFlush(Task.createTask(
                project, "배포 준비", "점검 목록 정리", null, null, LocalDateTime.now().plusDays(1), false));
    }

    @AfterEach
    void cleanUp() {
        taskRepository.deleteById(task.getId());
        projectRepository.deleteById(project.getId());
        userRepository.deleteById(user.getId());
    }

    @Test
    @DisplayName("주간 요약은 LLM을 부르는 동안 트랜잭션도 요청 단위 EntityManager도 잡혀 있지 않다")
    void weeklySummaryCallsLlmOutsideTransaction() throws Exception {
        WeeklySummaryResult result = WeeklySummaryResult.of("요약", List.of(), List.of(), List.of(), "test");
        given(weeklySummaryGenerator.generate(any(), any(), anyInt(), any(), anyInt(), any(), any()))
                .willAnswer(invocation -> {
                    captureTransactionState();
                    return WeeklySummarySectionsResult.of(result, result);
                });

        perform(post("/api/projects/" + project.getId() + "/weekly-summary"));

        assertNoTransactionOrRequestEntityManager();
    }

    @Test
    @DisplayName("추천은 LLM을 부르는 동안 트랜잭션도 요청 단위 EntityManager도 잡혀 있지 않다")
    void recommendationCallsLlmOutsideTransaction() throws Exception {
        given(taskRecommendationGenerator.generate(any(), any(), anyInt(), any()))
                .willAnswer(invocation -> {
                    captureTransactionState();
                    return TaskRecommendationGenerationResult.of(List.of());
                });

        perform(get("/api/projects/" + project.getId() + "/task-recommendations"));

        assertNoTransactionOrRequestEntityManager();
    }

    private void captureTransactionState() {
        transactionActive.set(TransactionSynchronizationManager.isActualTransactionActive());
        requestEntityManager.set(TransactionSynchronizationManager.getResource(entityManagerFactory));
    }

    private void assertNoTransactionOrRequestEntityManager() {
        assertThat(transactionActive.get()).isFalse();
        assertThat(requestEntityManager.get()).isNull();
    }

    private void perform(MockHttpServletRequestBuilder request) throws Exception {
        String token = jwtTokenProvider.generateToken(user.getId(), user.getSessionVersion());
        mvc.perform(request.with(csrf()).cookie(new Cookie(SessionCookieService.SESSION_COOKIE, token)))
                .andExpect(status().isOk());
    }
}
