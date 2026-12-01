package com.taskflow.identity.user;

import com.taskflow.common.ErrorCode;
import com.taskflow.common.exception.BusinessException;
import com.taskflow.observability.TaskFlowMetrics;
import java.util.function.LongSupplier;
import lombok.RequiredArgsConstructor;
import org.springframework.stereotype.Component;

@Component
@RequiredArgsConstructor
public class DemoUsagePolicy implements UsagePolicy {

    private static final int PROJECT_LIMIT = 10;
    private static final int TASK_LIMIT = 100;
    private static final int MUTATION_LIMIT = 500;

    private final TaskFlowMetrics metrics;

    @Override
    public Provider provider() {
        return Provider.DEMO;
    }

    @Override
    public void beforeLock(Long userId) {}

    @Override
    public void beforeCreate(User user, UsageResource resource, LongSupplier ownedCount) {
        int limit = resource == UsageResource.PROJECT ? PROJECT_LIMIT : TASK_LIMIT;
        if (ownedCount.getAsLong() >= limit) {
            metrics.usageLimited("DEMO", "resource");
            throw new BusinessException(ErrorCode.RESOURCE_LIMIT);
        }
        beforeMutation(user);
    }

    @Override
    public void beforeMutation(User user) {
        if (user.getDemoMutationCount() >= MUTATION_LIMIT) {
            metrics.usageLimited("DEMO", "mutation");
            throw new BusinessException(ErrorCode.MUTATION_LIMIT);
        }
        user.incrementDemoMutationCount();
    }
}
