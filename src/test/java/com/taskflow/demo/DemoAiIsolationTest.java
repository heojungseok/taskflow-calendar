package com.taskflow.demo;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyList;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.verify;
import static org.mockito.Mockito.verifyNoInteractions;

import com.taskflow.assistant.llm.FakeLlmProvider;
import com.taskflow.assistant.recommendation.ProjectTaskRecommendationService;
import com.taskflow.assistant.recommendation.cache.TaskRecommendationCacheService;
import com.taskflow.assistant.recommendation.dto.TaskRecommendationCacheStatus;
import com.taskflow.assistant.recommendation.generator.TaskRecommendationGenerator;
import com.taskflow.assistant.search.ProjectTaskSearchService;
import com.taskflow.assistant.search.SearchProperties;
import com.taskflow.assistant.search.SemanticSearchStatus;
import com.taskflow.assistant.search.TaskSearchEmbeddingService;
import com.taskflow.assistant.search.TaskSearchEmbeddingStore;
import com.taskflow.assistant.search.exception.TaskSearchGenerationException;
import com.taskflow.assistant.search.generator.TaskSearchIntentParser;
import com.taskflow.assistant.summary.ProjectWeeklySummaryService;
import com.taskflow.assistant.summary.cache.WeeklySummaryCacheService;
import com.taskflow.assistant.summary.dto.WeeklySummaryCacheStatus;
import com.taskflow.assistant.summary.generator.WeeklySummaryGenerator;
import com.taskflow.calendarsync.outbox.TaskSyncStateResolver;
import com.taskflow.common.ErrorCode;
import com.taskflow.common.TimeZones;
import com.taskflow.identity.security.SecurityContextHelper;
import com.taskflow.identity.user.Provider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.observability.TaskFlowMetrics;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.project.ProjectRepository;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskRepository;
import io.micrometer.core.instrument.simple.SimpleMeterRegistry;
import java.time.Clock;
import java.time.Instant;
import java.util.List;
import java.util.Optional;
import java.util.Set;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.springframework.ai.embedding.EmbeddingModel;
import org.springframework.security.authentication.UsernamePasswordAuthenticationToken;
import org.springframework.security.core.context.SecurityContextHolder;
import org.springframework.test.util.ReflectionTestUtils;
import org.springframework.transaction.PlatformTransactionManager;
import org.springframework.transaction.support.TransactionTemplate;

class DemoAiIsolationTest {

    private final Long userId = 1L;
    private final Long projectId = 2L;
    private final User demo = User.createDemoUser("demo", Instant.now().plusSeconds(3_600));
    private final Project project = Project.of("Demo", userId);

    @BeforeEach
    void authenticate() {
        SecurityContextHolder.getContext()
                .setAuthentication(new UsernamePasswordAuthenticationToken(userId, null, List.of()));
    }

    @AfterEach
    void clear() {
        SecurityContextHolder.clearContext();
    }

    @Test
    void summarySkipsGeneratorAndCacheWhenNoTasks() {
        ProjectRepository projects = mock(ProjectRepository.class);
        TaskRepository tasks = mock(TaskRepository.class);
        WeeklySummaryGenerator generator = mock(WeeklySummaryGenerator.class);
        TaskSyncStateResolver sync = mock(TaskSyncStateResolver.class);
        WeeklySummaryCacheService cache = mock(WeeklySummaryCacheService.class);
        UserRepository users = mock(UserRepository.class);
        given(projects.findByIdAndOwnerUserId(projectId, userId)).willReturn(Optional.of(project));
        given(tasks.findAllByProjectIdAndDeletedFalse(projectId)).willReturn(List.of());
        given(sync.resolveAll(List.of())).willReturn(List.of());
        given(users.findById(userId)).willReturn(Optional.of(demo));

        ProjectWeeklySummaryService service = new ProjectWeeklySummaryService(
                projects,
                tasks,
                generator,
                sync,
                cache,
                FakeLlmProvider.returning("{}").client(),
                users,
                Clock.system(TimeZones.SERVICE_ZONE),
                new TransactionTemplate(mock(PlatformTransactionManager.class)));

        assertEquals(
                WeeklySummaryCacheStatus.DEMO_LOCAL,
                service.generateWeeklySummary(projectId).getCacheStatus());
        verifyNoInteractions(generator, cache);
    }

    @Test
    void recommendationSkipsGeneratorAndCache() {
        ProjectRepository projects = mock(ProjectRepository.class);
        TaskRepository tasks = mock(TaskRepository.class);
        TaskSyncStateResolver sync = mock(TaskSyncStateResolver.class);
        TaskRecommendationGenerator generator = mock(TaskRecommendationGenerator.class);
        TaskRecommendationCacheService cache = mock(TaskRecommendationCacheService.class);
        UserRepository users = mock(UserRepository.class);
        given(projects.findByIdAndOwnerUserId(projectId, userId)).willReturn(Optional.of(project));
        given(tasks.findAllByProjectIdAndDeletedFalse(projectId)).willReturn(List.of());
        given(users.findById(userId)).willReturn(Optional.of(demo));

        ProjectTaskRecommendationService service = new ProjectTaskRecommendationService(
                projects,
                tasks,
                sync,
                generator,
                cache,
                FakeLlmProvider.returning("{}").client(),
                users,
                Clock.system(TimeZones.SERVICE_ZONE),
                new TransactionTemplate(mock(PlatformTransactionManager.class)));

        assertEquals(
                TaskRecommendationCacheStatus.DEMO_LOCAL,
                service.getRecommendations(projectId).getCacheStatus());
        verifyNoInteractions(generator, cache);
    }

    @Test
    void searchSkipsEmbeddingClient() {
        TaskRepository tasks = mock(TaskRepository.class);
        TaskSyncStateResolver sync = mock(TaskSyncStateResolver.class);
        TaskSearchIntentParser parser = mock(TaskSearchIntentParser.class);
        TaskSearchEmbeddingService embeddings = mock(TaskSearchEmbeddingService.class);
        SecurityContextHolder.getContext()
                .setAuthentication(new UsernamePasswordAuthenticationToken(
                        userId, null, SecurityContextHelper.authoritiesOf(Provider.DEMO)));
        given(tasks.findAllByDeletedFalseAndProject_OwnerUserId(userId)).willReturn(List.of());
        given(sync.resolveAll(List.of())).willReturn(List.of());
        given(parser.parse("데모"))
                .willThrow(new TaskSearchGenerationException(ErrorCode.LLM_BUSY, "LLM concurrency limit reached"));

        ProjectTaskSearchService service = new ProjectTaskSearchService(
                tasks,
                sync,
                parser,
                embeddings,
                new TransactionTemplate(mock(PlatformTransactionManager.class)),
                Clock.system(TimeZones.SERVICE_ZONE));

        assertEquals(SemanticSearchStatus.DISABLED, service.search("데모").getSemanticStatus());
        verify(parser).parse("데모");
        verifyNoInteractions(embeddings);
    }

    @Test
    void searchRefreshRequestSkipsDemoOwner() {
        SearchProperties properties = new SearchProperties();
        properties.setSemanticEnabled(true);
        TaskSearchEmbeddingStore store = mock(TaskSearchEmbeddingStore.class);
        TaskRepository tasks = mock(TaskRepository.class);
        UserRepository users = mock(UserRepository.class);
        Task task = Task.createTask(project, "Demo", null, null, null, null, false);
        given(store.isAvailable()).willReturn(true);
        given(users.findById(userId)).willReturn(Optional.of(demo));
        EmbeddingModel embeddingModel = mock(EmbeddingModel.class);

        TaskSearchEmbeddingService service = new TaskSearchEmbeddingService(
                properties,
                store,
                tasks,
                users,
                new TaskFlowMetrics(new SimpleMeterRegistry()),
                embeddingModel,
                null,
                null);

        service.requestRefreshOfStale(List.of(task));

        verify(store, never()).findHashesByTaskIds(anyList());
        verifyNoInteractions(embeddingModel);
    }

    @Test
    void embeddingRefreshByTaskIdSkipsDemoOwner() {
        SearchProperties properties = new SearchProperties();
        properties.setSemanticEnabled(true);
        TaskSearchEmbeddingStore store = mock(TaskSearchEmbeddingStore.class);
        TaskRepository tasks = mock(TaskRepository.class);
        UserRepository users = mock(UserRepository.class);
        Task task = Task.createTask(project, "Demo", null, null, null, null, false);
        given(store.isAvailable()).willReturn(true);
        ReflectionTestUtils.setField(task, "id", 7L);
        ReflectionTestUtils.setField(demo, "id", userId);
        given(users.findAllById(Set.of(userId))).willReturn(List.of(demo));
        given(tasks.findAllByIdInAndDeletedFalse(List.of(7L))).willReturn(List.of(task));
        EmbeddingModel embeddingModel = mock(EmbeddingModel.class);

        TaskSearchEmbeddingService service = new TaskSearchEmbeddingService(
                properties,
                store,
                tasks,
                users,
                new TaskFlowMetrics(new SimpleMeterRegistry()),
                embeddingModel,
                new TransactionTemplate(mock(PlatformTransactionManager.class)),
                null);

        service.refreshTasks(List.of(7L));

        verifyNoInteractions(embeddingModel);
        verify(store, never()).upsert(any(), any(), any(), anyList());
    }
}
