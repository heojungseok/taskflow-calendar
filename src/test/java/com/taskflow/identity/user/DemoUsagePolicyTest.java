package com.taskflow.identity.user;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.verify;

import com.taskflow.common.ErrorCode;
import com.taskflow.common.exception.BusinessException;
import com.taskflow.observability.TaskFlowMetrics;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.CsvSource;

class DemoUsagePolicyTest {

    private final TaskFlowMetrics metrics = mock(TaskFlowMetrics.class);
    private final DemoUsagePolicy policy = new DemoUsagePolicy(metrics);

    @ParameterizedTest
    @CsvSource({"PROJECT, 10", "TASK, 100"})
    @DisplayName("DEMO 사용자는 리소스 개수 상한에 닿으면 RESOURCE_LIMIT로 거절하고 변경 횟수를 올리지 않는다")
    void rejectsCreateAtResourceLimit(UsageResource resource, long limit) {
        User user = demoUser(10);

        BusinessException error =
                assertThrows(BusinessException.class, () -> policy.beforeCreate(user, resource, () -> limit));

        assertEquals(ErrorCode.RESOURCE_LIMIT, error.getErrorCode());
        verify(user, never()).incrementDemoMutationCount();
        verify(metrics).usageLimited("DEMO", "resource");
    }

    @Test
    @DisplayName("DEMO 사용자는 상한 아래면 생성할 때 변경 횟수를 하나 올린다")
    void countsCreateAsMutation() {
        User user = demoUser(10);

        policy.beforeCreate(user, UsageResource.TASK, () -> 99L);

        verify(user).incrementDemoMutationCount();
    }

    @Test
    @DisplayName("DEMO 사용자는 변경 500회에 닿으면 MUTATION_LIMIT로 거절한다")
    void rejectsMutationAtLimit() {
        User user = demoUser(500);

        BusinessException error = assertThrows(BusinessException.class, () -> policy.beforeMutation(user));

        assertEquals(ErrorCode.MUTATION_LIMIT, error.getErrorCode());
        verify(user, never()).incrementDemoMutationCount();
        verify(metrics).usageLimited("DEMO", "mutation");
    }

    private User demoUser(int mutationCount) {
        User user = mock(User.class);
        given(user.getDemoMutationCount()).willReturn(mutationCount);
        return user;
    }
}
