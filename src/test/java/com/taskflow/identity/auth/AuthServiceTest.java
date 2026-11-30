package com.taskflow.identity.auth;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.eq;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.verify;

import com.taskflow.common.ErrorCode;
import com.taskflow.common.exception.BusinessException;
import com.taskflow.identity.security.AuthSession;
import com.taskflow.identity.security.JwtTokenProvider;
import com.taskflow.identity.user.Provider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.observability.TaskFlowMetrics;
import java.time.Instant;
import java.time.temporal.ChronoUnit;
import java.util.Optional;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.mockito.ArgumentCaptor;
import org.mockito.Mock;
import org.mockito.junit.jupiter.MockitoExtension;

@ExtendWith(MockitoExtension.class)
class AuthServiceTest {

    private static final Long USER_ID = 7L;
    private static final int SESSION_VERSION = 3;
    private static final int MAX_ACTIVE_DEMO = 2;
    private static final String CLIENT_IP = "203.0.113.7";

    @Mock
    private UserRepository userRepository;

    @Mock
    private JwtTokenProvider jwtTokenProvider;

    @Mock
    private TaskFlowMetrics metrics;

    @Mock
    private DemoIpLimiter demoIpLimiter;

    private AuthService authService;

    @BeforeEach
    void setUp() {
        authService = new AuthService(userRepository, jwtTokenProvider, metrics, demoIpLimiter, MAX_ACTIVE_DEMO);
    }

    @Test
    void createDemoSessionUsesSavedUserVersionAndOneExplicitExpiry() {
        User savedUser = mock(User.class);
        given(savedUser.getId()).willReturn(USER_ID);
        given(savedUser.getSessionVersion()).willReturn(SESSION_VERSION);
        given(savedUser.getProvider()).willReturn(Provider.DEMO);
        given(demoIpLimiter.tryAcquire(eq(CLIENT_IP), any(Instant.class))).willReturn(true);
        given(userRepository.save(any(User.class))).willReturn(savedUser);
        given(jwtTokenProvider.generateToken(eq(USER_ID), eq(SESSION_VERSION), any(Instant.class)))
                .willReturn("jwt");
        Instant before = Instant.now().truncatedTo(ChronoUnit.SECONDS);

        AuthSession session = authService.createDemoSession(CLIENT_IP);

        Instant after = Instant.now().truncatedTo(ChronoUnit.SECONDS);
        ArgumentCaptor<Instant> expiresAtCaptor = ArgumentCaptor.forClass(Instant.class);
        verify(jwtTokenProvider).generateToken(eq(USER_ID), eq(SESSION_VERSION), expiresAtCaptor.capture());
        Instant expiresAt = expiresAtCaptor.getValue();
        assertThat(expiresAt).isAfterOrEqualTo(before.plusSeconds(86_400)).isBeforeOrEqualTo(after.plusSeconds(86_400));
        assertThat(expiresAt.getNano()).isZero();
        assertThat(session).isEqualTo(new AuthSession("jwt", USER_ID, Provider.DEMO, expiresAt));

        ArgumentCaptor<User> userCaptor = ArgumentCaptor.forClass(User.class);
        verify(userRepository).save(userCaptor.capture());
        assertThat(userCaptor.getValue().getExpiresAt()).isEqualTo(expiresAt);
        verify(metrics).demoSessionStarted();
    }

    @Test
    @DisplayName("만료 전 DEMO 사용자가 상한에 이르면 새 DEMO를 만들지 않고 거절한다")
    void createDemoSessionRejectsWhenActiveDemoUsersReachCapacity() {
        given(userRepository.countByProviderAndExpiresAtAfter(eq(Provider.DEMO), any(Instant.class)))
                .willReturn((long) MAX_ACTIVE_DEMO);

        assertThatThrownBy(() -> authService.createDemoSession(CLIENT_IP))
                .isInstanceOfSatisfying(
                        BusinessException.class,
                        e -> assertThat(e.getErrorCode()).isEqualTo(ErrorCode.DEMO_CAPACITY_REACHED));
        verify(userRepository, never()).save(any(User.class));
        verify(metrics).demoCapacityRejected();
        verify(demoIpLimiter, never()).tryAcquire(any(), any());
    }

    @Test
    @DisplayName("같은 IP의 24시간 DEMO 한도를 넘으면 DEMO를 만들지 않고 거절한다")
    void createDemoSessionRejectsWhenIpLimitIsReached() {
        given(demoIpLimiter.tryAcquire(eq(CLIENT_IP), any(Instant.class))).willReturn(false);

        assertThatThrownBy(() -> authService.createDemoSession(CLIENT_IP))
                .isInstanceOfSatisfying(
                        BusinessException.class,
                        e -> assertThat(e.getErrorCode()).isEqualTo(ErrorCode.DEMO_IP_LIMIT));
        verify(userRepository, never()).save(any(User.class));
        verify(metrics).demoIpLimitRejected();
    }

    @Test
    void sessionUserTypeComesFromUserProvider() {
        User user = mock(User.class);
        given(user.getProvider()).willReturn(Provider.GOOGLE);
        given(userRepository.findById(USER_ID)).willReturn(Optional.of(user));

        assertThat(authService.findUserType(USER_ID)).contains(Provider.GOOGLE);
    }

    @Test
    void missingUserHasNoSessionUserType() {
        given(userRepository.findById(USER_ID)).willReturn(Optional.empty());

        assertThat(authService.findUserType(USER_ID)).isEmpty();
    }

    @Test
    void logoutInvalidatesSessionsUnderUserLock() {
        User user = mock(User.class);
        given(userRepository.findByIdForUpdate(USER_ID)).willReturn(Optional.of(user));

        authService.logout(USER_ID);

        verify(user).invalidateSessions();
    }

    @Test
    void logoutFailsWhenAuthenticatedUserIsMissing() {
        given(userRepository.findByIdForUpdate(USER_ID)).willReturn(Optional.empty());

        assertThatThrownBy(() -> authService.logout(USER_ID))
                .isInstanceOf(IllegalStateException.class)
                .hasMessage("Authenticated user not found");
    }
}
