package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;

import com.taskflow.config.JpaAuditingConfig;
import com.taskflow.identity.user.User;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.task.Task;
import java.time.LocalDateTime;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.UUID;
import javax.sql.DataSource;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.data.jpa.test.autoconfigure.DataJpaTest;
import org.springframework.boot.jdbc.test.autoconfigure.AutoConfigureTestDatabase;
import org.springframework.boot.jpa.test.autoconfigure.TestEntityManager;
import org.springframework.context.annotation.Import;
import org.springframework.jdbc.core.JdbcTemplate;

@DataJpaTest
@AutoConfigureTestDatabase(replace = AutoConfigureTestDatabase.Replace.NONE)
@Import(JpaAuditingConfig.class)
class TaskSearchEmbeddingStoreOwnerScopeTest {

    @Autowired
    private TestEntityManager em;

    @Autowired
    private DataSource dataSource;

    private TaskSearchEmbeddingStore store;
    private List<Double> vector;

    @BeforeEach
    void setUp() {
        GeminiSearchProperties properties = new GeminiSearchProperties();
        properties.setSchemaManagementEnabled(true);
        store = new TaskSearchEmbeddingStore(new JdbcTemplate(dataSource), properties);
        store.initialize();
        vector = new ArrayList<>(Collections.nCopies(properties.getEmbeddingDimensions(), 0.01d));
    }

    @Test
    @DisplayName("유사도 검색은 요청한 사용자의 삭제되지 않은 Task만 후보로 돌려준다")
    void similarityIsScopedToOwnersLiveTasks() {
        Task mine = task(user("mine"), "배포 점검");
        Task deleted = task(mine.getProject().getOwnerUserId(), "지난 배포");
        deleted.markAsDeleted();
        Task others = task(user("other"), "배포 점검");
        em.flush();
        for (Task task : List.of(mine, deleted, others)) {
            store.upsert(task.getId(), task.getTitle(), "hash-" + task.getId(), vector);
        }

        assertThat(store.searchSimilar(vector, 50, mine.getProject().getOwnerUserId()))
                .containsOnlyKeys(mine.getId());
    }

    @Test
    @DisplayName("임베딩하는 사이 Task가 지워져 저장이 실패해도 의미 검색은 계속 켜져 있다")
    void upsertForRemovedTaskKeepsStoreAvailable() {
        store.upsert(Long.MAX_VALUE, "사라진 Task", "hash-gone", vector);

        assertThat(store.isAvailable()).isTrue();
    }

    private Long user(String name) {
        return em.persist(User.createGoogleUser(name + "-" + UUID.randomUUID() + "@example.test", name))
                .getId();
    }

    private Task task(Long ownerUserId, String title) {
        Project project = em.persist(Project.of("임베딩 범위", ownerUserId));
        return em.persist(Task.createTask(project, title, "", null, null, LocalDateTime.now(), false));
    }
}
