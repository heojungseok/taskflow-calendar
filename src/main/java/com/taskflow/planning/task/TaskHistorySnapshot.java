package com.taskflow.planning.task;

/** Task 변경 이력에 남기는 before/after 문자열. */
final class TaskHistorySnapshot {

    private static final int DESCRIPTION_LIMIT = 200;

    private TaskHistorySnapshot() {}

    /**
     * Task의 현재 상태를 문자열 스냅샷으로 생성
     */
    static String buildTaskSnapshot(Task task) {
        return String.format(
                "title=%s, description=%s, status=%s, assigneeUserId=%s, startAt=%s, dueAt=%s, calendarSyncEnabled=%s",
                task.getTitle(),
                shortened(task.getDescription()),
                task.getStatus().name(),
                task.getAssignee() != null ? task.getAssignee().getId() : "null",
                task.getStartAt() != null ? task.getStartAt().toString() : "null",
                task.getDueAt() != null ? task.getDueAt().toString() : "null",
                task.getCalendarSyncEnabled());
    }

    private static String shortened(String description) {
        if (description == null) {
            return "null";
        }
        if (description.length() <= DESCRIPTION_LIMIT) {
            return description;
        }
        int end = Character.isHighSurrogate(description.charAt(DESCRIPTION_LIMIT - 1))
                ? DESCRIPTION_LIMIT - 1
                : DESCRIPTION_LIMIT;
        return description.substring(0, end) + "…(총 " + description.codePointCount(0, description.length()) + "자)";
    }
}
