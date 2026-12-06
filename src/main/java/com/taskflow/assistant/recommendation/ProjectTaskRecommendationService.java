package com.taskflow.assistant.recommendation;

import com.taskflow.assistant.llm.LlmClient;
import com.taskflow.assistant.llm.LlmFeature;
import com.taskflow.assistant.recommendation.cache.TaskRecommendationCacheService;
import com.taskflow.assistant.recommendation.dto.ProjectTaskRecommendationItemResponse;
import com.taskflow.assistant.recommendation.dto.ProjectTaskRecommendationResponse;
import com.taskflow.assistant.recommendation.dto.TaskRecommendationCacheStatus;
import com.taskflow.assistant.recommendation.exception.TaskRecommendationGenerationException;
import com.taskflow.assistant.recommendation.generator.TaskRecommendationGenerationResult;
import com.taskflow.assistant.recommendation.generator.TaskRecommendationGenerator;
import com.taskflow.assistant.recommendation.generator.TaskRecommendationItemResult;
import com.taskflow.calendarsync.outbox.TaskSyncSnapshot;
import com.taskflow.calendarsync.outbox.TaskSyncStateResolver;
import com.taskflow.identity.security.SecurityContextHelper;
import com.taskflow.identity.user.Provider;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.project.ProjectRepository;
import com.taskflow.planning.project.exception.ProjectNotFoundException;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskRepository;
import com.taskflow.planning.task.TaskStatus;
import java.time.Clock;
import java.time.Instant;
import java.time.LocalDate;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.stream.Collectors;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Service;
import org.springframework.transaction.support.TransactionTemplate;

@Slf4j
@Service
@RequiredArgsConstructor
public class ProjectTaskRecommendationService {

    private static final int MAX_CANDIDATE_COUNT = 8;
    private static final int MAX_RECOMMENDATION_COUNT = 5;

    private final ProjectRepository projectRepository;
    private final TaskRepository taskRepository;
    private final TaskSyncStateResolver taskSyncStateResolver;
    private final TaskRecommendationGenerator taskRecommendationGenerator;
    private final TaskRecommendationCacheService taskRecommendationCacheService;
    private final LlmClient llmClient;
    private final UserRepository userRepository;
    private final Clock clock;
    private final TransactionTemplate transactionTemplate;

    public ProjectTaskRecommendationResponse getRecommendations(Long projectId) {
        RecommendationInput input = Objects.requireNonNull(transactionTemplate.execute(status -> load(projectId)));
        Project project = input.project();
        boolean demo = input.demo();
        Instant generatedAt = input.generatedAt();
        LocalDate today = input.today();
        if (input.prioritizedSnapshots().isEmpty()) {
            return ProjectTaskRecommendationResponse.of(
                    project,
                    generatedAt,
                    demo ? TaskRecommendationCacheStatus.DEMO_LOCAL : TaskRecommendationCacheStatus.LIVE,
                    0,
                    0,
                    List.of());
        }
        List<TaskSyncSnapshot> prioritizedSnapshots = input.prioritizedSnapshots();
        int recommendationCount =
                Math.min(MAX_RECOMMENDATION_COUNT, Math.max(1, (int) Math.ceil(prioritizedSnapshots.size() * 0.3d)));
        List<TaskSyncSnapshot> candidates =
                prioritizedSnapshots.stream().limit(MAX_CANDIDATE_COUNT).collect(Collectors.toList());

        if (demo) {
            return demoRecommendationsOrLocal(input, candidates, recommendationCount);
        }

        String cacheKey = TaskRecommendationCacheKeys.cacheKey(
                project, candidates, recommendationCount, llmClient.modelId(LlmFeature.RECOMMENDATION));
        if (taskRecommendationCacheService.isEnabled()) {
            ProjectTaskRecommendationResponse cached = taskRecommendationCacheService
                    .find(cacheKey)
                    .map(response -> response.withCacheStatus(TaskRecommendationCacheStatus.CACHE_HIT))
                    .orElse(null);
            if (cached != null) {
                return cached;
            }
        }

        TaskRecommendationGenerationResult generated =
                taskRecommendationGenerator.generate(project, candidates, recommendationCount, today);
        ProjectTaskRecommendationResponse response = buildResponse(
                project, generatedAt, prioritizedSnapshots.size(), candidates, generated.getItems(), today);

        if (taskRecommendationCacheService.isEnabled()) {
            taskRecommendationCacheService.save(cacheKey, response);
        }

        return response;
    }

    private ProjectTaskRecommendationResponse demoRecommendationsOrLocal(
            RecommendationInput input, List<TaskSyncSnapshot> candidates, int recommendationCount) {
        try {
            TaskRecommendationGenerationResult generated = taskRecommendationGenerator.generate(
                    input.project(), candidates, recommendationCount, input.today());
            return buildResponse(
                    input.project(),
                    input.generatedAt(),
                    input.prioritizedSnapshots().size(),
                    candidates,
                    generated.getItems(),
                    input.today());
        } catch (TaskRecommendationGenerationException e) {
            log.info(
                    "Demo recommendation fell back to local response. projectId={}, errorCode={}",
                    input.project().getId(),
                    e.getErrorCode().getCode());
            return demoRecommendations(input, candidates, recommendationCount);
        }
    }

    private ProjectTaskRecommendationResponse demoRecommendations(
            RecommendationInput input, List<TaskSyncSnapshot> candidates, int recommendationCount) {
        List<TaskRecommendationItemResult> localItems = candidates.stream()
                .limit(recommendationCount)
                .map(candidate -> TaskRecommendationItemResult.of(
                        candidate.getTask().getId(),
                        "DEMO",
                        candidate.getTask().getStatus().name(),
                        "현재 상태와 마감일 기준 로컬 추천"))
                .collect(Collectors.toList());
        return buildResponse(
                        input.project(),
                        input.generatedAt(),
                        input.prioritizedSnapshots().size(),
                        candidates,
                        localItems,
                        input.today())
                .withCacheStatus(TaskRecommendationCacheStatus.DEMO_LOCAL);
    }

    private RecommendationInput load(Long projectId) {
        Long userId = SecurityContextHelper.getCurrentUserId();
        Project project = projectRepository
                .findByIdAndOwnerUserId(projectId, userId)
                .orElseThrow(() -> new ProjectNotFoundException(projectId));
        boolean demo = userRepository
                .findById(userId)
                .map(user -> user.getProvider() == Provider.DEMO)
                .orElse(false);
        LocalDate today = LocalDate.now(clock);
        List<Task> eligibleTasks = taskRepository.findAllByProjectIdAndDeletedFalse(projectId).stream()
                .filter(task -> task.getStatus() != TaskStatus.DONE)
                .collect(Collectors.toList());
        List<TaskSyncSnapshot> prioritizedSnapshots = taskSyncStateResolver.resolveAll(eligibleTasks).stream()
                .sorted(RecommendationCandidateScorer.comparator(today))
                .collect(Collectors.toList());
        return new RecommendationInput(project, demo, today, Instant.now(), prioritizedSnapshots);
    }

    private record RecommendationInput(
            Project project,
            boolean demo,
            LocalDate today,
            Instant generatedAt,
            List<TaskSyncSnapshot> prioritizedSnapshots) {}

    private ProjectTaskRecommendationResponse buildResponse(
            Project project,
            Instant generatedAt,
            int totalEligibleTaskCount,
            List<TaskSyncSnapshot> candidates,
            List<TaskRecommendationItemResult> generatedItems,
            LocalDate today) {
        Map<Long, TaskSyncSnapshot> candidateMap = new LinkedHashMap<>();
        Map<Long, Integer> candidateScoreMap = new LinkedHashMap<>();
        for (TaskSyncSnapshot candidate : candidates) {
            Long taskId = candidate.getTask().getId();
            candidateMap.put(taskId, candidate);
            candidateScoreMap.put(taskId, RecommendationCandidateScorer.score(candidate, today));
        }

        List<ProjectTaskRecommendationItemResponse> items = new ArrayList<>();
        int rank = 1;
        for (TaskRecommendationItemResult generatedItem : generatedItems) {
            TaskSyncSnapshot snapshot = candidateMap.get(generatedItem.getTaskId());
            if (snapshot == null) {
                continue;
            }

            Task task = snapshot.getTask();
            items.add(ProjectTaskRecommendationItemResponse.of(
                    task.getId(),
                    rank++,
                    candidateScoreMap.getOrDefault(task.getId(), 0),
                    task.getTitle(),
                    task.getStatus(),
                    task.getDueAt(),
                    task.getCalendarSyncEnabled(),
                    task.getCalendarEventId(),
                    snapshot.getSyncState(),
                    generatedItem.getPrimaryTag(),
                    generatedItem.getSecondaryTag(),
                    generatedItem.getReason()));
        }

        return ProjectTaskRecommendationResponse.of(
                project,
                generatedAt,
                TaskRecommendationCacheStatus.LIVE,
                totalEligibleTaskCount,
                candidates.size(),
                items);
    }
}
