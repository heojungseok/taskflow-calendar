package com.taskflow.planning.task;

import static org.assertj.core.api.Assertions.assertThat;

import com.taskflow.config.JpaAuditingConfig;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.project.ProjectRepository;
import java.time.Instant;
import java.time.LocalDateTime;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.data.jpa.test.autoconfigure.DataJpaTest;
import org.springframework.boot.jdbc.test.autoconfigure.AutoConfigureTestDatabase;
import org.springframework.boot.jpa.test.autoconfigure.TestEntityManager;
import org.springframework.context.annotation.Import;

@DataJpaTest
@AutoConfigureTestDatabase(replace = AutoConfigureTestDatabase.Replace.NONE)
@Import(JpaAuditingConfig.class)
class TaskCalendarEventIdRepositoryTest {

    @Autowired
    UserRepository users;

    @Autowired
    ProjectRepository projects;

    @Autowired
    TaskRepository tasks;

    @Autowired
    TestEntityManager em;

    @Test
    @DisplayName("삭제된 Task의 eventId도 소유자 범위에서 읽고, 다른 사용자에게는 돌려주지 않는다")
    void findsEventIdOfDeletedTaskOnlyForOwner() {
        User owner = users.save(User.createDemoUser("event-owner", Instant.now().plusSeconds(3600)));
        User other = users.save(User.createDemoUser("event-other", Instant.now().plusSeconds(3600)));
        Task task = syncedTask(owner);
        tasks.updateCalendarEventIdOwnedBy(task.getId(), "evt-1", owner.getId());
        Task loaded = tasks.findById(task.getId()).orElseThrow();
        em.refresh(loaded);
        loaded.markAsDeleted();
        em.flush();
        em.clear();

        assertThat(tasks.findCalendarEventIdOwnedBy(task.getId(), owner.getId()))
                .contains("evt-1");
        assertThat(tasks.findCalendarEventIdOwnedBy(task.getId(), other.getId()))
                .isEmpty();
    }

    @Test
    @DisplayName("Task 삭제 저장은 그사이 다른 트랜잭션이 쓴 calendarEventId를 읽어 둔 null로 덮지 않는다")
    void deletingTaskKeepsEventIdWrittenMeanwhile() {
        User owner = users.save(User.createDemoUser("event-race", Instant.now().plusSeconds(3600)));
        Task task = syncedTask(owner);
        Task loadedBeforeWorkerWrite = tasks.findById(task.getId()).orElseThrow();

        tasks.updateCalendarEventIdOwnedBy(task.getId(), "evt-race", owner.getId());
        loadedBeforeWorkerWrite.markAsDeleted();
        em.flush();
        em.clear();

        assertThat(tasks.findCalendarEventIdOwnedBy(task.getId(), owner.getId()))
                .contains("evt-race");
    }

    @Test
    @DisplayName("그사이 동기화가 꺼진 Task에는 eventId를 저장하지 않는다")
    void doesNotStoreEventIdWhenSyncDisabledMeanwhile() {
        User owner =
                users.save(User.createDemoUser("event-sync-off", Instant.now().plusSeconds(3600)));
        Task task = syncedTask(owner);
        Task loaded = tasks.findById(task.getId()).orElseThrow();
        loaded.update(loaded.getTitle(), null, null, null, loaded.getDueAt(), false);
        em.flush();
        em.clear();

        assertThat(tasks.updateCalendarEventIdOwnedBy(task.getId(), "evt-off", owner.getId()))
                .isZero();
    }

    private Task syncedTask(User owner) {
        Project project = projects.save(Project.of("calendar-event-id", owner.getId()));
        LocalDateTime dueAt = LocalDateTime.of(2026, 12, 2, 18, 0);
        Task task = tasks.save(Task.createTask(project, "sync", null, owner, null, dueAt, true));
        em.flush();
        em.clear();
        return task;
    }
}
