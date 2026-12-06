package com.taskflow.assistant.recommendation;

import com.taskflow.calendarsync.outbox.TaskSyncSnapshot;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskSyncState;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.ZoneOffset;
import java.util.Comparator;

final class RecommendationCandidateScorer {

    private static final int DEFAULT_EVENT_DURATION_HOURS = 1;
    private static final int RECENT_UPDATE_HOURS = 24;

    private RecommendationCandidateScorer() {}

    static Comparator<TaskSyncSnapshot> comparator(LocalDate today) {
        return Comparator.comparingInt((TaskSyncSnapshot snapshot) -> score(snapshot, today))
                .reversed()
                .thenComparing(
                        snapshot -> snapshot.getTask().getDueAt(), Comparator.nullsLast(Comparator.naturalOrder()))
                .thenComparing(
                        snapshot -> snapshot.getTask().getUpdatedAt(), Comparator.nullsLast(Comparator.reverseOrder()))
                .thenComparing(snapshot -> snapshot.getTask().getId(), Comparator.nullsLast(Comparator.naturalOrder()));
    }

    static int score(TaskSyncSnapshot snapshot, LocalDate today) {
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

    private static int dueUrgencyScore(Task task, LocalDate today) {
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

    private static int syncRiskScore(TaskSyncSnapshot snapshot) {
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

    private static int recentActivityScore(Task task) {
        if (task.getUpdatedAt() == null) {
            return 0;
        }
        if (task.getUpdatedAt().isAfter(LocalDateTime.now(ZoneOffset.UTC).minusHours(RECENT_UPDATE_HOURS))) {
            return 20;
        }
        return 0;
    }

    private static int descriptionPresenceScore(Task task) {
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
