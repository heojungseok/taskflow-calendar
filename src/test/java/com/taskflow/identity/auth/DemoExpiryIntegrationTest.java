package com.taskflow.identity.auth;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.BDDMockito.given;

import com.taskflow.identity.security.AuthSession;
import com.taskflow.identity.security.JwtTokenProvider;
import com.taskflow.identity.user.Provider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import java.time.Instant;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.data.domain.Limit;
import org.springframework.test.context.bean.override.mockito.MockitoBean;
import org.springframework.transaction.support.TransactionSynchronizationManager;

@SpringBootTest(properties = "outbox.worker.enabled=false")
class DemoExpiryIntegrationTest {

    @Autowired
    AuthService authService;

    @Autowired
    UserRepository users;

    @Autowired
    JwtTokenProvider jwtTokenProvider;

    @MockitoBean
    DemoIpLimiter demoIpLimiter;

    private Long userId;

    @AfterEach
    void cleanUp() {
        if (userId != null) {
            users.deleteById(userId);
        }
    }

    @Test
    void persistedDemoJwtAndResponseShareOneExpiryInstant() {
        given(demoIpLimiter.tryAcquire(any(), any())).willReturn(true);
        AuthSession session = authService.createDemoSession("203.0.113.10");
        userId = session.userId();
        User persisted = users.findById(userId).orElseThrow();
        Instant expiresAt = session.expiresAt();

        assertThat(expiresAt.getNano()).isZero();
        assertThat(persisted.getExpiresAt()).isEqualTo(expiresAt);
        assertThat(jwtTokenProvider.getExpiration(session.token())).isEqualTo(expiresAt);
        assertThat(persisted.isSessionActive(0, expiresAt.minusNanos(1))).isTrue();
        assertThat(persisted.isSessionActive(0, expiresAt)).isFalse();
        assertThat(users.findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(
                        Provider.DEMO, expiresAt.minusSeconds(1), Limit.of(100)))
                .extracting(User::getId)
                .doesNotContain(userId);
        assertThat(users.findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(
                        Provider.DEMO, expiresAt, Limit.of(100)))
                .extracting(User::getId)
                .contains(userId);
    }

    @Test
    @DisplayName("IP 한도 확인(Redis)은 DB 트랜잭션 밖에서 부른다")
    void ipLimiterIsCalledOutsideDatabaseTransaction() {
        given(demoIpLimiter.tryAcquire(any(), any())).willAnswer(invocation -> {
            assertThat(TransactionSynchronizationManager.isActualTransactionActive())
                    .isFalse();
            return true;
        });

        userId = authService.createDemoSession("203.0.113.11").userId();
    }
}
