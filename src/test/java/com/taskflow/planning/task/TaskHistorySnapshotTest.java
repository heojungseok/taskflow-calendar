package com.taskflow.planning.task;

import static org.assertj.core.api.Assertions.assertThat;

import com.taskflow.planning.project.Project;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

class TaskHistorySnapshotTest {

    @Test
    @DisplayName("200자를 넘는 설명은 앞 200자와 전체 길이만 이력에 남긴다")
    void longDescriptionIsShortenedWithItsLength() {
        String description = "가".repeat(200) + "나".repeat(3_800);

        String snapshot = TaskHistorySnapshot.buildTaskSnapshot(task(description));

        assertThat(snapshot)
                .contains("description=" + "가".repeat(200) + "…(총 4000자)")
                .doesNotContain("나");
    }

    @Test
    @DisplayName("200자 이하 설명은 그대로 남긴다")
    void shortDescriptionIsKeptAsIs() {
        String description = "가".repeat(200);

        String snapshot = TaskHistorySnapshot.buildTaskSnapshot(task(description));

        assertThat(snapshot).contains("description=" + description + ",");
    }

    @Test
    @DisplayName("자르는 위치에 이모지가 걸리면 반쪽 문자를 남기지 않는다")
    void shortenedDescriptionNeverEndsWithHalfOfSurrogatePair() {
        String description = "가".repeat(199) + "😀" + "나".repeat(10);

        String snapshot = TaskHistorySnapshot.buildTaskSnapshot(task(description));

        assertThat(snapshot).contains("description=" + "가".repeat(199) + "…(총 210자)");
    }

    private static Task task(String description) {
        return Task.createTask(Project.of("project", 1L), "task", description, null, null, null, false);
    }
}
