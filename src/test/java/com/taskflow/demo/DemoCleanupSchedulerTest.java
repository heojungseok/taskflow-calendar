package com.taskflow.demo;

import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.eq;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.doThrow;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.times;
import static org.mockito.Mockito.verify;

import com.taskflow.identity.user.Provider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.observability.TaskFlowMetrics;
import java.util.List;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.boot.test.context.runner.ApplicationContextRunner;

class DemoCleanupSchedulerTest {

    private final ApplicationContextRunner contextRunner = new ApplicationContextRunner()
            .withUserConfiguration(DemoCleanupScheduler.class)
            .withBean(UserRepository.class, () -> mock(UserRepository.class))
            .withBean(DemoCleanupService.class, () -> mock(DemoCleanupService.class))
            .withBean(TaskFlowMetrics.class, () -> mock(TaskFlowMetrics.class));

    @Test
    void cleanupSchedulerCanBeDisabledForRecoveryVerification() {
        contextRunner
                .withPropertyValues("taskflow.demo.cleanup.enabled=false")
                .run(context -> org.assertj.core.api.Assertions.assertThat(context)
                        .doesNotHaveBean(DemoCleanupScheduler.class));
    }

    @Test
    void cleanupSchedulerRemainsEnabledByDefault() {
        contextRunner.run(context ->
                org.assertj.core.api.Assertions.assertThat(context).hasSingleBean(DemoCleanupScheduler.class));
    }

    @Test
    void oneUserFailureDoesNotStopNextUser() {
        UserRepository users = mock(UserRepository.class);
        DemoCleanupService cleanup = mock(DemoCleanupService.class);
        TaskFlowMetrics metrics = mock(TaskFlowMetrics.class);
        User first = mock(User.class);
        User second = mock(User.class);
        given(first.getId()).willReturn(1L);
        given(second.getId()).willReturn(2L);
        given(users.findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(eq(Provider.DEMO), any(), any()))
                .willReturn(List.of(first, second));
        doThrow(new IllegalStateException("fk")).when(cleanup).cleanup(eq(1L), any());

        new DemoCleanupScheduler(users, cleanup, metrics).cleanupExpiredUsers();

        verify(cleanup).cleanup(eq(2L), any());
    }

    @Test
    @DisplayName("만료 사용자가 한 묶음(100명)을 넘으면 같은 실행에서 다음 묶음도 정리한다")
    void fullBatchIsFollowedByNextBatchInSameRun() {
        UserRepository users = mock(UserRepository.class);
        DemoCleanupService cleanup = mock(DemoCleanupService.class);
        List<User> fullBatch = expiredUsers(100);
        List<User> lastBatch = expiredUsers(1);
        given(users.findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(eq(Provider.DEMO), any(), any()))
                .willReturn(fullBatch, lastBatch);
        given(cleanup.cleanup(any(), any())).willReturn(true);

        new DemoCleanupScheduler(users, cleanup, mock(TaskFlowMetrics.class)).cleanupExpiredUsers();

        verify(cleanup, times(101)).cleanup(any(), any());
    }

    @Test
    @DisplayName("한 번 실행에서 묶음을 20번까지만 정리한다")
    void oneRunStopsAfterTwentyBatches() {
        UserRepository users = mock(UserRepository.class);
        DemoCleanupService cleanup = mock(DemoCleanupService.class);
        List<User> fullBatch = expiredUsers(100);
        given(users.findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(eq(Provider.DEMO), any(), any()))
                .willReturn(fullBatch);
        given(cleanup.cleanup(any(), any())).willReturn(true);

        new DemoCleanupScheduler(users, cleanup, mock(TaskFlowMetrics.class)).cleanupExpiredUsers();

        verify(users, times(20))
                .findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(eq(Provider.DEMO), any(), any());
    }

    @Test
    @DisplayName("묶음 안에서 정리에 실패한 사용자가 있으면 같은 실행에서 다시 묻지 않는다")
    void batchWithFailureEndsTheRun() {
        UserRepository users = mock(UserRepository.class);
        DemoCleanupService cleanup = mock(DemoCleanupService.class);
        List<User> fullBatch = expiredUsers(100);
        given(users.findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(eq(Provider.DEMO), any(), any()))
                .willReturn(fullBatch);
        given(cleanup.cleanup(any(), any())).willReturn(true);
        doThrow(new IllegalStateException("fk")).when(cleanup).cleanup(eq(1L), any());

        new DemoCleanupScheduler(users, cleanup, mock(TaskFlowMetrics.class)).cleanupExpiredUsers();

        verify(users, times(1))
                .findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(eq(Provider.DEMO), any(), any());
    }

    @Test
    @DisplayName("묶음 안에 지우지 못한 사용자(처리 중 Outbox 등)가 있으면 같은 실행에서 다시 묻지 않는다")
    void batchWithSkippedUserEndsTheRun() {
        UserRepository users = mock(UserRepository.class);
        DemoCleanupService cleanup = mock(DemoCleanupService.class);
        List<User> fullBatch = expiredUsers(100);
        given(users.findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(eq(Provider.DEMO), any(), any()))
                .willReturn(fullBatch);
        given(cleanup.cleanup(any(), any())).willReturn(true);
        given(cleanup.cleanup(eq(1L), any())).willReturn(false);

        new DemoCleanupScheduler(users, cleanup, mock(TaskFlowMetrics.class)).cleanupExpiredUsers();

        verify(users, times(1))
                .findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(eq(Provider.DEMO), any(), any());
    }

    private static List<User> expiredUsers(int count) {
        List<User> expired = new java.util.ArrayList<>();
        for (long id = 1; id <= count; id++) {
            User user = mock(User.class);
            given(user.getId()).willReturn(id);
            expired.add(user);
        }
        return expired;
    }
}
