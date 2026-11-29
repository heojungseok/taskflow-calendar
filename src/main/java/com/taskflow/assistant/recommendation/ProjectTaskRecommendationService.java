package com.taskflow.assistant.recommendation;

import com.taskflow.assistant.llm.LlmClient;
import com.taskflow.assistant.llm.LlmFeature;
import com.taskflow.assistant.recommendation.cache.TaskRecommendationCacheService;
import com.taskflow.assistant.recommendation.dto.ProjectTaskRecommendationItemResponse;
import com.taskflow.assistant.recommendation.dto.ProjectTaskRecommendationResponse;
import com.taskflow.assistant.recommendation.dto.TaskRecommendationCacheStatus;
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
import com.taskflow.planning.task.TaskSyncState;
import java.time.Clock;
import java.time.Instant;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.Comparator;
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
    private static final int DEFAULT_EVENT_DURATION_HOURS = 1;
    private static final int RECENT_UPDATE_HOURS = 24;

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
            return demoRecommendations(input, candidates, recommendationCount);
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
                .sorted(candidateComparator(today))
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
            candidateScoreMap.put(taskId, candidateScore(candidate, today));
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

    private Comparator<TaskSyncSnapshot> candidateComparator(LocalDate today) {
        return Comparator.comparingInt((TaskSyncSnapshot snapshot) -> candidateScore(snapshot, today))
                .reversed()
                .thenComparing(
                        snapshot -> snapshot.getTask().getDueAt(), Comparator.nullsLast(Comparator.naturalOrder()))
                .thenComparing(
                        snapshot -> snapshot.getTask().getUpdatedAt(), Comparator.nullsLast(Comparator.reverseOrder()))
                .thenComparing(snapshot -> snapshot.getTask().getId(), Comparator.nullsLast(Comparator.naturalOrder()));
    }

    private int candidateScore(TaskSyncSnapshot snapshot, LocalDate today) {
        Task task = snapshot.getTask();
        int score = 0;

        switch (task.getStatus()) {
            case BLOCKED -> score += 110;
            case IN_PROGRESS -> score += 60;
            case REQUESTED -> score += 40;
            default -> {}
        }

        score += dueUrgencyScore(task, today);
        score += syncRiskScore(snapshot);
        score += recentActivityScore(task);
        score += descriptionPresenceScore(task);
        return score;
    }

    private int dueUrgencyScore(Task task, LocalDate today) {
        if (task.getDueAt() == null) {
            return 0;
        }

        LocalDate dueDate = task.getDueAt().toLocalDate();
        if (dueDate.isBefore(today)) {
            return 120;
        }
        if (!dueDate.isAfter(today.plusDays(1))) {
            return 95;
        }
        if (!dueDate.isAfter(today.plusDays(3))) {
            return 70;
        }
        if (!dueDate.isAfter(today.plusDays(7))) {
            return 45;
        }
        return 0;
    }

    private int syncRiskScore(TaskSyncSnapshot snapshot) {
        int score = 0;
        TaskSyncState syncState = snapshot.getSyncState();
        if (syncState == TaskSyncState.FAILED_SYNC || syncState == TaskSyncState.DELETE_FAILED) {
            score += 85;
        } else if (syncState == TaskSyncState.PENDING_SYNC || syncState == TaskSyncState.DELETE_PENDING) {
            score += 60;
        }

        if (snapshot.getLatestOutboxStatus() != null) {
            switch (snapshot.getLatestOutboxStatus()) {
                case FAILED -> score += 45;
                case PENDING, PROCESSING -> score += 25;
                default -> {}
            }
        }

        return score;
    }

    private int recentActivityScore(Task task) {
        if (task.getUpdatedAt() == null) {
            return 0;
        }
        if (task.getUpdatedAt().isAfter(LocalDateTime.now(ZoneOffset.UTC).minusHours(RECENT_UPDATE_HOURS))) {
            return 20;
        }
        return 0;
    }

    private int descriptionPresenceScore(Task task) {
        int score = 0;
        if (task.getDescription() != null && !task.getDescription().isBlank()) {
            score += 10;
        }

        LocalDateTime effectiveEventStartAt = task.getStartAt() != null
                ? task.getStartAt()
                : (task.getDueAt() != null ? task.getDueAt().minusHours(DEFAULT_EVENT_DURATION_HOURS) : null);
        if (effectiveEventStartAt != null && task.getDueAt() != null) {
            score += 8;
        }
        return score;
    }
}
