package com.taskflow.identity.oauth;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyString;
import static org.mockito.BDDMockito.willAnswer;

import com.google.api.client.googleapis.auth.oauth2.GoogleTokenResponse;
import com.google.api.client.http.HttpHeaders;
import com.google.api.client.http.HttpResponseException;
import com.taskflow.common.exception.NonRetryableIntegrationException;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import jakarta.persistence.EntityManagerFactory;
import java.time.LocalDateTime;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;
import javax.sql.DataSource;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.test.context.bean.override.mockito.MockitoSpyBean;
import org.springframework.transaction.PlatformTransactionManager;
import org.springframework.transaction.support.TransactionSynchronizationManager;
import org.springframework.transaction.support.TransactionTemplate;

@SpringBootTest(properties = {"outbox.worker.enabled=false"})
class GoogleOAuthOutsideTransactionTest {

    @MockitoSpyBean
    private GoogleOAuthService service;

    @Autowired
    private OAuthGoogleTokenRepository tokenRepository;

    @Autowired
    private UserRepository userRepository;

    @Autowired
    private PlatformTransactionManager transactionManager;

    @Autowired
    private DataSource dataSource;

    @Autowired
    private EntityManagerFactory entityManagerFactory;

    private final AtomicBoolean transactionActive = new AtomicBoolean(true);
    private final AtomicReference<Object> connection = new AtomicReference<>("unset");
    private final AtomicReference<Object> entityManager = new AtomicReference<>("unset");

    private User user;

    @BeforeEach
    void setUp() {
        user = userRepository.saveAndFlush(
                User.createGoogleUser("oauth-tx-" + UUID.randomUUID() + "@example.test", "OAuth Tx"));
        tokenRepository.saveAndFlush(OAuthGoogleToken.create(
                user.getId(),
                "old-access",
                "refresh-token",
                LocalDateTime.now().plusMinutes(1),
                "https://www.googleapis.com/auth/calendar.events.owned"));
    }

    @AfterEach
    void cleanUp() {
        tokenRepository.findByUserId(user.getId()).ifPresent(tokenRepository::delete);
        userRepository.deleteById(user.getId());
    }

    @Test
    @DisplayName("연결 해제는 Google revoke를 부르는 동안 트랜잭션도 커넥션도 잡혀 있지 않고, 끝나면 토큰과 세션이 정리된다")
    void disconnectRevokesOutsideTransaction() throws Exception {
        int sessionVersionBefore = user.getSessionVersion();
        willAnswer(invocation -> {
                    captureState();
                    return 200;
                })
                .given(service)
                .revokeToken(anyString());

        boolean confirmed = service.disconnect(user.getId());

        assertThat(confirmed).isTrue();
        assertNothingHeld();
        assertThat(tokenRepository.existsByUserId(user.getId())).isFalse();
        assertThat(userRepository.findById(user.getId()).orElseThrow().getSessionVersion())
                .isGreaterThan(sessionVersionBefore);
    }

    @Test
    @DisplayName("토큰 갱신은 Google을 부르는 동안 트랜잭션도 커넥션도 잡혀 있지 않고, 끝나면 새 access token이 저장된다")
    void refreshCallsGoogleOutsideTransaction() throws Exception {
        GoogleTokenResponse response = new GoogleTokenResponse();
        response.set("access_token", "new-access");
        response.set("expires_in", 3600L);
        willAnswer(invocation -> {
                    captureState();
                    return response;
                })
                .given(service)
                .requestTokenRefresh(any());

        service.refreshAccessToken(user.getId());

        assertNothingHeld();
        assertThat(tokenRepository.findByUserId(user.getId()).orElseThrow().getAccessToken())
                .isEqualTo("new-access");
    }

    @Test
    @DisplayName("갱신 중 다른 트랜잭션이 연결을 해제하면 토큰이 되살아나지 않는다")
    void refreshDoesNotResurrectTokenDisconnectedDuringGoogleCall() throws Exception {
        GoogleTokenResponse response = new GoogleTokenResponse();
        response.set("access_token", "new-access");
        response.set("expires_in", 3600L);
        willAnswer(invocation -> {
                    new TransactionTemplate(transactionManager)
                            .executeWithoutResult(status -> tokenRepository.deleteByUserId(user.getId()));
                    return response;
                })
                .given(service)
                .requestTokenRefresh(any());

        service.refreshAccessToken(user.getId());

        assertThat(tokenRepository.existsByUserId(user.getId())).isFalse();
    }

    @Test
    @DisplayName("invalid_grant 응답이면 DB에서 토큰이 실제로 지워지고 NonRetryable이 던져진다")
    void invalidGrantDeletesTokenFromDatabase() throws Exception {
        HttpResponseException invalidGrant = new HttpResponseException.Builder(400, "Bad Request", new HttpHeaders())
                .setContent("{\"error\":\"invalid_grant\"}")
                .build();
        willAnswer(invocation -> {
                    throw invalidGrant;
                })
                .given(service)
                .requestTokenRefresh(any());

        assertThatThrownBy(() -> service.refreshAccessToken(user.getId()))
                .isInstanceOf(NonRetryableIntegrationException.class);

        assertThat(tokenRepository.existsByUserId(user.getId())).isFalse();
    }

    private void captureState() {
        transactionActive.set(TransactionSynchronizationManager.isActualTransactionActive());
        connection.set(TransactionSynchronizationManager.getResource(dataSource));
        entityManager.set(TransactionSynchronizationManager.getResource(entityManagerFactory));
    }

    private void assertNothingHeld() {
        assertThat(transactionActive.get()).isFalse();
        assertThat(connection.get()).isNull();
        assertThat(entityManager.get()).isNull();
    }
}
