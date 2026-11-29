package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.anyString;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.verify;
import static org.springframework.security.test.web.servlet.request.SecurityMockMvcRequestPostProcessors.csrf;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

import com.taskflow.assistant.search.generator.TaskSearchIntentParser;
import com.taskflow.identity.security.JwtTokenProvider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.identity.web.SessionCookieService;
import jakarta.persistence.EntityManagerFactory;
import jakarta.servlet.http.Cookie;
import java.time.Instant;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicReference;
import org.hibernate.engine.spi.SessionImplementor;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.webmvc.test.autoconfigure.AutoConfigureMockMvc;
import org.springframework.http.MediaType;
import org.springframework.orm.jpa.EntityManagerHolder;
import org.springframework.test.context.bean.override.mockito.MockitoBean;
import org.springframework.test.web.servlet.MockMvc;
import org.springframework.transaction.support.TransactionSynchronizationManager;

@SpringBootTest(properties = {"outbox.worker.enabled=false", "gemini.search.semantic-enabled=false"})
@AutoConfigureMockMvc
class SearchIntentOutsideTransactionTest {

    @Autowired
    private MockMvc mvc;

    @Autowired
    private UserRepository userRepository;

    @Autowired
    private JwtTokenProvider jwtTokenProvider;

    @Autowired
    private EntityManagerFactory entityManagerFactory;

    @MockitoBean
    private TaskSearchIntentParser taskSearchIntentParser;

    private Long testUserId;

    @AfterEach
    void cleanUpOwnUser() {
        if (testUserId != null) {
            userRepository.deleteById(testUserId);
        }
    }

    @Test
    @DisplayName("의도 해석을 기다리는 동안 트랜잭션도 DB 커넥션도 잡혀 있지 않다")
    void parsesIntentWithoutTransactionOrConnection() throws Exception {
        User user = save(User.createGoogleUser("search-tx-" + UUID.randomUUID() + "@example.test", "Search Tx"));
        AtomicReference<Boolean> transactionActive = new AtomicReference<>();
        AtomicReference<EntityManagerHolder> requestEntityManager = new AtomicReference<>();
        AtomicReference<Boolean> connectionHeld = new AtomicReference<>();
        given(taskSearchIntentParser.parse(anyString())).willAnswer(invocation -> {
            transactionActive.set(TransactionSynchronizationManager.isActualTransactionActive());
            EntityManagerHolder holder =
                    (EntityManagerHolder) TransactionSynchronizationManager.getResource(entityManagerFactory);
            requestEntityManager.set(holder);
            connectionHeld.set(holder != null && holdsConnection(holder));
            return SearchIntentNormalizer.localIntent(invocation.getArgument(0));
        });

        search(user, "이번 주 배포 일정");

        assertThat(transactionActive.get()).isFalse();
        assertThat(requestEntityManager.get()).isNotNull();
        assertThat(connectionHeld.get()).isFalse();
    }

    @Test
    @DisplayName("DEMO 사용자의 검색은 의도 해석 모델을 부르지 않는다")
    void demoUserSkipsIntentParser() throws Exception {
        User demo = save(
                User.createDemoUser("demo-" + UUID.randomUUID(), Instant.now().plusSeconds(3_600)));

        search(demo, "이번 주 배포 일정");

        verify(taskSearchIntentParser, never()).parse(anyString());
    }

    private User save(User user) {
        User saved = userRepository.saveAndFlush(user);
        testUserId = saved.getId();
        return saved;
    }

    private void search(User user, String query) throws Exception {
        String token = jwtTokenProvider.generateToken(user.getId(), user.getSessionVersion());
        mvc.perform(post("/api/search/tasks")
                        .with(csrf())
                        .cookie(new Cookie(SessionCookieService.SESSION_COOKIE, token))
                        .contentType(MediaType.APPLICATION_JSON)
                        .content("{\"query\":\"" + query + "\"}"))
                .andExpect(status().isOk());
    }

    private boolean holdsConnection(EntityManagerHolder holder) {
        return holder.getEntityManager()
                .unwrap(SessionImplementor.class)
                .getJdbcCoordinator()
                .getLogicalConnection()
                .isPhysicallyConnected();
    }
}
