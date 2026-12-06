package com.taskflow.assistant.summary;

import com.taskflow.assistant.summary.dto.WeeklySummaryCacheStatus;
import com.taskflow.assistant.summary.dto.WeeklySummaryResponse;
import com.taskflow.assistant.summary.dto.WeeklySummaryResult;
import com.taskflow.assistant.summary.dto.WeeklySummarySectionResponse;
import com.taskflow.calendarsync.outbox.TaskSyncSnapshot;
import com.taskflow.planning.project.Project;
import java.time.Instant;
import java.time.LocalDate;
import java.util.List;

final class DemoWeeklySummaryResponses {

    private static final SummaryTaskSelector TASK_SELECTOR = new SummaryTaskSelector();

    private DemoWeeklySummaryResponses() {}

    static WeeklySummaryResponse build(
            Project project,
            LocalDate weekStart,
            LocalDate weekEnd,
            Instant generatedAt,
            List<TaskSyncSnapshot> syncedTasks,
            List<TaskSyncSnapshot> unsyncedTasks) {
        return WeeklySummaryResponse.of(
                project,
                weekStart,
                weekEnd,
                generatedAt,
                WeeklySummaryCacheStatus.DEMO_LOCAL,
                syncedTasks.size() + unsyncedTasks.size(),
                syncedTasks.size(),
                unsyncedTasks.size(),
                demoSection(syncedTasks, SummaryBucket.SYNCED),
                demoSection(unsyncedTasks, SummaryBucket.UNSYNCED));
    }

    private static WeeklySummarySectionResponse demoSection(List<TaskSyncSnapshot> tasks, SummaryBucket bucket) {
        if (tasks.isEmpty()) {
            return WeeklySummarySectionResponse.of(
                    0, 0, WeeklySummaryResult.empty(bucket.getEmptySummary(), bucket.getEmptyNextActions()));
        }
        List<TaskSyncSnapshot> included = TASK_SELECTOR.selectIncludedTasks(tasks, bucket);
        return WeeklySummarySectionResponse.of(
                tasks.size(),
                included.size(),
                WeeklySummaryResult.of(
                        "데모 로컬 요약: " + tasks.size() + "개의 Task가 있습니다.",
                        List.of(),
                        List.of(),
                        List.of("우선순위가 높은 Task부터 진행해보세요."),
                        "demo-local"));
    }
}
