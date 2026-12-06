package com.taskflow.assistant.recommendation;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyInt;
import static org.mockito.ArgumentMatchers.eq;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.verify;
import static org.mockito.Mockito.when;

import com.taskflow.assistant.llm.FakeLlmProvider;
import com.taskflow.assistant.recommendation.cache.TaskRecommendationCacheService;
import com.taskflow.assistant.recommendation.dto.ProjectTaskRecommendationResponse;
import com.taskflow.assistant.recommendation.dto.TaskRecommendationCacheStatus;
import com.taskflow.assistant.recommendation.generator.TaskRecommendationGenerationResult;
import com.taskflow.assistant.recommendation.generator.TaskRecommendationGenerator;
import com.taskflow.assistant.recommendation.generator.TaskRecommendationItemResult;
import com.taskflow.calendarsync.outbox.TaskSyncSnapshot;
import com.taskflow.calendarsync.outbox.TaskSyncStateResolver;
import com.taskflow.common.TimeZones;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.project.ProjectRepository;
import com.taskflow.planning.project.exception.ProjectNotFoundException;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskRepository;
import com.taskflow.planning.task.TaskStatus;
import com.taskflow.planning.task.TaskSyncState;
import java.time.Clock;
import java.time.Instant;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.util.List;
import java.util.Optional;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.mockito.ArgumentMatchers;
import org.mockito.Mock;
import org.mockito.Mockito;
import org.mockito.junit.jupiter.MockitoExtension;
import org.springframework.security.authentication.UsernamePasswordAuthenticationToken;
import org.springframework.security.core.context.SecurityContextHolder;
import org.springframework.transaction.PlatformTransactionManager;
import org.springframework.transaction.support.TransactionTemplate;

@ExtendWith(MockitoExtension.class)
class ProjectTaskRecommendationServiceTest {

    /**
     * 소유권 격리가 들어간 뒤로 서비스가 현재 사용자를 요구한다.
     * SecurityContextHolder는 스레드 로컬이라 테스트 간에 새어나가므로 명시적으로 설정하고 정리한다.
     */
    @org.junit.jupiter.api.BeforeEach
    void setUpSecurityContext() {
        SecurityContextHolder.getContext().setAuthentication(new UsernamePasswordAuthenticationToken(1L, null, null));
    }

    @AfterEach
    void clearSecurityContext() {
        SecurityContextHolder.clearContext();
    }

    @Mock
    private ProjectRepository projectRepository;

    @Mock
    private TaskRepository taskRepository;

    @Mock
    private TaskSyncStateResolver taskSyncStateResolver;

    @Mock
    private TaskRecommendationGenerator taskRecommendationGenerator;

    @Mock
    private TaskRecommendationCacheService taskRecommendationCacheService;

    @Mock
    private UserRepository userRepository;

    private ProjectTaskRecommendationService service;

    private Project project;

    @BeforeEach
    void setUp() {
        service = new ProjectTaskRecommendationService(
                projectRepository,
                taskRepository,
                taskSyncStateResolver,
                taskRecommendationGenerator,
                taskRecommendationCacheService,
                FakeLlmProvider.returning("{}").client(),
                userRepository,
                Clock.system(TimeZones.SERVICE_ZONE),
                new TransactionTemplate(mock(PlatformTransactionManager.class)));
        project = Project.of("TaskFlow", 1L);
        stubResolveAllViaResolve();
    }

    /**
     * 서비스는 목록을 resolveAll로 한 번에 해석한다(N+1 제거).
     * 이 테스트가 보는 것은 후보 선정·정렬이므로 기존 Task별 resolve 스텁을 그대로 쓴다.
     */
    private void stubResolveAllViaResolve() {
        Mockito.lenient()
                .when(taskSyncStateResolver.resolveAll(ArgumentMatchers.anyList()))
                .thenAnswer(invocation -> {
                    List<Task> tasks = invocation.getArgument(0);
                    return tasks.stream().map(taskSyncStateResolver::resolve).toList();
                });
    }

    @Test
    @DisplayName("getRecommendations_프로젝트없음_예외발생")
    void getRecommendations_projectNotFound() {
        when(projectRepository.findByIdAndOwnerUserId(1L, 1L)).thenReturn(Optional.empty());

        assertThrows(ProjectNotFoundException.class, () -> service.getRecommendations(1L));
    }

    @Test
    @DisplayName("getRecommendations_DONE만있으면_빈추천반환")
    void getRecommendations_onlyDoneTasks_returnsEmpty() {
        Task doneTask = task("정리 완료", TaskStatus.DONE, LocalDateTime.now().plusDays(1));

        when(projectRepository.findByIdAndOwnerUserId(1L, 1L)).thenReturn(Optional.of(project));
        when(taskRepository.findAllByProjectIdAndDeletedFalse(1L)).thenReturn(List.of(doneTask));

        ProjectTaskRecommendationResponse response = service.getRecommendations(1L);

        assertEquals(0, response.getTotalEligibleTaskCount());
        assertEquals(0, response.getRecommendedCount());
        assertEquals(TaskRecommendationCacheStatus.LIVE, response.getCacheStatus());
        verify(taskRecommendationGenerator, never()).generate(any(), any(), anyInt(), any());
    }

    @Test
    @DisplayName("getRecommendations_미완료Task기준30퍼센트최대5개를적용한다")
    void getRecommendations_appliesRatioAndMaxCount() {
        List<Task> tasks = List.of(
                task("1", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(1)),
                task("2", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(2)),
                task("3", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(3)),
                task("4", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(4)),
                task("5", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(5)),
                task("6", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(6)),
                task("7", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(7)),
                task("8", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(8)),
                task("9", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(9)),
                task("10", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(10)),
                task("11", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(11)),
                task("12", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(12)),
                task("13", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(13)),
                task("14", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(14)),
                task("15", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(15)),
                task("16", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(16)),
                task("17", TaskStatus.REQUESTED, LocalDateTime.now().plusDays(17)));

        when(projectRepository.findByIdAndOwnerUserId(1L, 1L)).thenReturn(Optional.of(project));
        when(taskRepository.findAllByProjectIdAndDeletedFalse(1L)).thenReturn(tasks);
        for (Task task : tasks) {
            when(taskSyncStateResolver.resolve(task)).thenReturn(snapshot(task, TaskSyncState.SYNC_DISABLED));
        }
        when(taskRecommendationCacheService.isEnabled()).thenReturn(false);
        when(taskRecommendationGenerator.generate(eq(project), any(), eq(5), any()))
                .thenReturn(TaskRecommendationGenerationResult.of(List.of(
                        TaskRecommendationItemResult.of(tasks.get(0).getId(), "태그1", "보조1", "이유1"),
                        TaskRecommendationItemResult.of(tasks.get(1).getId(), "태그2", "보조2", "이유2"),
                        TaskRecommendationItemResult.of(tasks.get(2).getId(), "태그3", null, "이유3"),
                        TaskRecommendationItemResult.of(tasks.get(3).getId(), "태그4", null, "이유4"),
                        TaskRecommendationItemResult.of(tasks.get(4).getId(), "태그5", null, "이유5"))));

        ProjectTaskRecommendationResponse response = service.getRecommendations(1L);

        assertEquals(17, response.getTotalEligibleTaskCount());
        assertEquals(5, response.getRecommendedCount());
        assertEquals(5, response.getItems().size());
        verify(taskRecommendationGenerator)
                .generate(eq(project), any(), eq(5), eq(LocalDate.now(TimeZones.SERVICE_ZONE))); // 서비스와 같은 KST 날짜
    }

    @Test
    @DisplayName("getRecommendations_캐시히트면생성기를호출하지않는다")
    void getRecommendations_cacheHit() {
        Task task = task("API 설계", TaskStatus.IN_PROGRESS, LocalDateTime.now().plusDays(1));

        when(projectRepository.findByIdAndOwnerUserId(1L, 1L)).thenReturn(Optional.of(project));
        when(taskRepository.findAllByProjectIdAndDeletedFalse(1L)).thenReturn(List.of(task));
        when(taskSyncStateResolver.resolve(task)).thenReturn(snapshot(task, TaskSyncState.SYNCED));
        when(taskRecommendationCacheService.isEnabled()).thenReturn(true);
        when(taskRecommendationCacheService.find(any()))
                .thenReturn(Optional.of(ProjectTaskRecommendationResponse.of(
                        project, Instant.now(), TaskRecommendationCacheStatus.LIVE, 1, 1, List.of())));

        ProjectTaskRecommendationResponse response = service.getRecommendations(1L);

        assertEquals(TaskRecommendationCacheStatus.CACHE_HIT, response.getCacheStatus());
        verify(taskRecommendationGenerator, never()).generate(any(), any(), anyInt(), any());
    }

    private Task stubDemoUserWithOneTask() {
        Task task = task("API 설계", TaskStatus.IN_PROGRESS, LocalDateTime.now().plusDays(1));
        when(userRepository.findById(1L))
                .thenReturn(Optional.of(com.taskflow.identity.user.User.createDemoUser(
                        "demo-1", Instant.parse("2026-12-07T00:00:00Z"))));
        when(projectRepository.findByIdAndOwnerUserId(1L, 1L)).thenReturn(Optional.of(project));
        when(taskRepository.findAllByProjectIdAndDeletedFalse(1L)).thenReturn(List.of(task));
        when(taskSyncStateResolver.resolve(task)).thenReturn(snapshot(task, TaskSyncState.SYNCED));
        return task;
    }

    @Test
    @DisplayName("getRecommendations_DEMO사용자도_실제LLM으로추천하고_캐시에저장하지않는다")
    void getRecommendations_demoUser_callsLlmWithoutCaching() {
        Task task = stubDemoUserWithOneTask();
        when(taskRecommendationGenerator.generate(eq(project), any(), eq(1), any()))
                .thenReturn(TaskRecommendationGenerationResult.of(
                        List.of(TaskRecommendationItemResult.of(task.getId(), "태그", "보조", "이유"))));

        ProjectTaskRecommendationResponse response = service.getRecommendations(1L);

        assertEquals(TaskRecommendationCacheStatus.LIVE, response.getCacheStatus());
        assertEquals("이유", response.getItems().get(0).getReason());
        verify(taskRecommendationCacheService, never()).save(any(), any());
    }

    @org.junit.jupiter.params.ParameterizedTest
    @org.junit.jupiter.params.provider.EnumSource(
            value = com.taskflow.common.ErrorCode.class,
            names = {"LLM_BUSY", "LLM_USER_LIMIT", "LLM_TIMEOUT", "LLM_INVALID_RESPONSE"})
    @DisplayName("getRecommendations_DEMO사용자가_한도초과나생성실패면_규칙추천으로대체한다")
    void getRecommendations_demoUserOverLimit_returnsLocalRecommendations(com.taskflow.common.ErrorCode code) {
        stubDemoUserWithOneTask();
        when(taskRecommendationGenerator.generate(eq(project), any(), eq(1), any()))
                .thenThrow(new com.taskflow.assistant.recommendation.exception.TaskRecommendationGenerationException(
                        code, "failed"));

        ProjectTaskRecommendationResponse response = service.getRecommendations(1L);

        assertEquals(TaskRecommendationCacheStatus.DEMO_LOCAL, response.getCacheStatus());
        assertEquals(1, response.getItems().size());
        verify(taskRecommendationCacheService, never()).save(any(), any());
    }

    private Task task(String title, TaskStatus status, LocalDateTime dueAt) {
        Task task = Task.createTask(project, title, title + " description", null, null, dueAt, true);
        if (status == TaskStatus.IN_PROGRESS || status == TaskStatus.BLOCKED) {
            task.changeStatus(status);
        } else if (status == TaskStatus.DONE) {
            task.changeStatus(TaskStatus.IN_PROGRESS);
            task.changeStatus(TaskStatus.DONE);
        }
        return task;
    }

    private TaskSyncSnapshot snapshot(Task task, TaskSyncState syncState) {
        return TaskSyncSnapshot.of(task, syncState, null, null, null);
    }
}
