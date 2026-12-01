package com.taskflow.identity.user;

import com.taskflow.common.ErrorCode;
import com.taskflow.common.exception.BusinessException;
import com.taskflow.common.ratelimit.RedisSlidingWindowLog;
import com.taskflow.observability.TaskFlowMetrics;
import java.time.Clock;
import java.time.Duration;
import java.util.function.LongSupplier;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.dao.DataAccessException;
import org.springframework.stereotype.Component;

@Slf4j
@Component
@RequiredArgsConstructor
public class GoogleUsagePolicy implements UsagePolicy {

    private static final int PROJECT_LIMIT = 50;
    private static final int TASK_LIMIT = 2000;
    private static final int MUTATION_LIMIT = 1000;
    private static final Duration MUTATION_WINDOW = Duration.ofHours(24);
    private static final String MUTATION_KEY_PREFIX = "usage:mutation:";

    private final RedisSlidingWindowLog window;
    private final TaskFlowMetrics metrics;
    private final Clock clock;

    @Override
    public Provider provider() {
        return Provider.GOOGLE;
    }

    @Override
    public void beforeLock(Long userId) {
        try {
            boolean acquired =
                    window.tryAcquire(MUTATION_KEY_PREFIX + userId, clock.instant(), MUTATION_WINDOW, MUTATION_LIMIT);
            if (!acquired) {
                metrics.usageLimited("GOOGLE", "mutation");
                throw new BusinessException(ErrorCode.MUTATION_LIMIT);
            }
        } catch (DataAccessException e) {
            metrics.rateLimiterUnavailable("google_mutation");
            log.warn(
                    "Google mutation limiter unavailable, allowing request. errorType={}",
                    e.getClass().getSimpleName());
        }
    }

    @Override
    public void beforeCreate(User user, UsageResource resource, LongSupplier ownedCount) {
        int limit = resource == UsageResource.PROJECT ? PROJECT_LIMIT : TASK_LIMIT;
        if (ownedCount.getAsLong() >= limit) {
            metrics.usageLimited("GOOGLE", "resource");
            throw new BusinessException(ErrorCode.RESOURCE_LIMIT);
        }
    }

    @Override
    public void beforeMutation(User user) {}
}
