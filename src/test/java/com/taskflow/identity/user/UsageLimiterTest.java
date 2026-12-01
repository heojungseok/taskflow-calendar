package com.taskflow.identity.user;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.eq;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.inOrder;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.verify;

import java.util.List;
import java.util.Optional;
import java.util.function.LongSupplier;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.mockito.InOrder;

class UsageLimiterTest {

    private UserRepository userRepository;
    private UsagePolicy demoPolicy;
    private UsagePolicy googlePolicy;
    private UsageLimiter limiter;

    @BeforeEach
    void setUp() {
        userRepository = mock(UserRepository.class);
        demoPolicy = mock(UsagePolicy.class);
        googlePolicy = mock(UsagePolicy.class);
        given(demoPolicy.provider()).willReturn(Provider.DEMO);
        given(googlePolicy.provider()).willReturn(Provider.GOOGLE);
        limiter = new UsageLimiter(userRepository, List.of(demoPolicy, googlePolicy));
    }

    @Test
    @DisplayName("사용자 행을 잠근 뒤 그 사용자의 provider에 맞는 정책으로 생성 한도를 검사한다")
    void dispatchesCreateToProviderPolicyAfterLockingUser() {
        User user = userOf(Provider.GOOGLE);
        LongSupplier ownedCount = () -> 3L;

        Provider provider = limiter.beforeCreate(1L, UsageResource.TASK, ownedCount);

        assertEquals(Provider.GOOGLE, provider);
        InOrder order = inOrder(userRepository, googlePolicy);
        order.verify(userRepository).findByIdForUpdate(1L);
        order.verify(googlePolicy).beforeCreate(user, UsageResource.TASK, ownedCount);
        verify(demoPolicy, never()).beforeCreate(any(), any(), any());
    }

    @Test
    @DisplayName("변경 한도도 사용자 provider의 정책으로 검사한다")
    void dispatchesMutationToProviderPolicy() {
        User user = userOf(Provider.DEMO);

        limiter.beforeMutation(1L);

        verify(demoPolicy).beforeMutation(eq(user));
        verify(googlePolicy, never()).beforeMutation(any());
    }

    @Test
    @DisplayName("Redis를 쓰는 사전 검사는 사용자 행을 잠그기 전에 한다")
    void runsPolicyPreCheckBeforeLockingUser() {
        User user = userOf(Provider.GOOGLE);

        limiter.beforeMutation(1L);

        InOrder order = inOrder(googlePolicy, userRepository);
        order.verify(googlePolicy).beforeLock(1L);
        order.verify(userRepository).findByIdForUpdate(1L);
        order.verify(googlePolicy).beforeMutation(user);
    }

    @Test
    @DisplayName("provider에 맞는 정책이 없으면 NPE 대신 이유를 밝힌 예외로 끝난다")
    void missingPolicyFailsWithClearError() {
        userOf(Provider.LOCAL);

        org.assertj.core.api.Assertions.assertThatThrownBy(() -> limiter.beforeMutation(1L))
                .isInstanceOf(IllegalStateException.class)
                .hasMessageContaining("LOCAL");
    }

    @Test
    @DisplayName("같은 provider의 정책이 둘이면 시작할 때 실패한다")
    void duplicateProviderPolicyFailsAtStartup() {
        UsagePolicy another = mock(UsagePolicy.class);
        given(another.provider()).willReturn(Provider.DEMO);

        org.assertj.core.api.Assertions.assertThatThrownBy(
                        () -> new UsageLimiter(userRepository, List.of(demoPolicy, another)))
                .isInstanceOf(IllegalStateException.class);
    }

    private User userOf(Provider provider) {
        User user = mock(User.class);
        given(user.getProvider()).willReturn(provider);
        given(userRepository.findProviderById(1L)).willReturn(Optional.of(provider));
        given(userRepository.findByIdForUpdate(1L)).willReturn(Optional.of(user));
        return user;
    }
}
