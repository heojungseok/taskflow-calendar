package com.taskflow.demo;

import static org.assertj.core.api.Assertions.assertThat;

import com.taskflow.calendarsync.outbox.CalendarOutbox;
import com.taskflow.calendarsync.outbox.CalendarOutboxRepository;
import com.taskflow.config.JpaAuditingConfig;
import com.taskflow.identity.oauth.OAuthGoogleTokenRepository;
import com.taskflow.identity.user.Provider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.project.ProjectRepository;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskChangeType;
import com.taskflow.planning.task.TaskHistory;
import com.taskflow.planning.task.TaskHistoryRepository;
import com.taskflow.planning.task.TaskRepository;
import java.time.Instant;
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
class DemoCleanupRepositoryTest {

    @Autowired
    UserRepository users;

    @Autowired
    ProjectRepository projects;

    @Autowired
    TaskRepository tasks;

    @Autowired
    TaskHistoryRepository histories;

    @Autowired
    CalendarOutboxRepository outboxes;

    @Autowired
    OAuthGoogleTokenRepository tokens;

    @Autowired
    TestEntityManager em;

    @Test
    @DisplayName("활성 DEMO 수에는 만료 전 DEMO 사용자만 들어가고 만료됐지만 정리 전인 사용자와 Google 사용자는 빠진다")
    void activeDemoCountIgnoresExpiredAndGoogleUsers() {
        Instant now = Instant.parse("2126-11-30T12:00:00Z");
        long before = users.countByProviderAndExpiresAtAfter(Provider.DEMO, now);
        users.save(User.createDemoUser("active", now.plusSeconds(60)));
        users.save(User.createDemoUser("expired", now.minusSeconds(60)));
        users.save(User.createDemoUser("boundary", now));
        users.save(User.createGoogleUser("count-google@example.test", "google"));

        assertThat(users.countByProviderAndExpiresAtAfter(Provider.DEMO, now)).isEqualTo(before + 1);
    }

    @Test
    void cleanupQueriesRemoveOwnedGraphInOneTransaction() {
        Instant threshold = Instant.now();
        User user = users.save(User.createDemoUser("cleanup-repository", threshold.minusSeconds(60)));
        Project project = projects.save(Project.of("cleanup", user.getId()));
        Task task = tasks.save(Task.createTask(project, "cleanup", null, user, null, null, false));
        histories.save(TaskHistory.builder()
                .task(task)
                .changedByUser(user)
                .changeType(TaskChangeType.CONTENT)
                .afterValue("created")
                .build());
        outboxes.save(CalendarOutbox.forUpsert(task.getId(), "{}"));
        em.flush();
        em.clear();

        DemoCleanupService service = new DemoCleanupService(users, outboxes, histories, tasks, projects, tokens);
        assertThat(service.cleanup(user.getId(), threshold)).isTrue();
        users.flush();
        em.clear();

        assertThat(users.findById(user.getId())).isEmpty();
        assertThat(projects.findById(project.getId())).isEmpty();
        assertThat(tasks.findById(task.getId())).isEmpty();
        assertThat(outboxes.findAll()).noneMatch(outbox -> outbox.getTaskId().equals(task.getId()));
    }
}
