package com.taskflow.assistant.llm;

import com.taskflow.common.ErrorCode;
import com.taskflow.common.exception.UnauthorizedException;
import com.taskflow.identity.security.SecurityContextHelper;
import com.taskflow.observability.TaskFlowMetrics;
import java.time.Clock;
import java.util.function.Supplier;
import org.springframework.stereotype.Component;

@Component
public class LlmCallGate {

    private static final int TOO_MANY_REQUESTS = 429;

    private final LlmUserQuota quota;
    private final LlmConcurrencyLimiter limiter;
    private final LlmLimitProperties properties;
    private final Clock clock;
    private final TaskFlowMetrics metrics;

    public LlmCallGate(
            LlmUserQuota quota,
            LlmConcurrencyLimiter limiter,
            LlmLimitProperties properties,
            Clock clock,
            TaskFlowMetrics metrics) {
        this.quota = quota;
        this.limiter = limiter;
        this.properties = properties;
        this.clock = clock;
        this.metrics = metrics;
    }

    public <T> T call(LlmFeature feature, Supplier<T> call) {
        consumeUserQuota(feature);
        try (LlmConcurrencyLimiter.Permit permit = acquirePermit(feature)) {
            return call.get();
        }
    }

    private LlmConcurrencyLimiter.Permit acquirePermit(LlmFeature feature) {
        try {
            return limiter.acquire(feature);
        } catch (LlmCallException e) {
            metrics.llmLimited("busy");
            throw e;
        }
    }

    private void consumeUserQuota(LlmFeature feature) {
        Long userId = currentUserId();
        if (userId == null) {
            return;
        }
        if (!quota.tryConsume(userId, properties.costOf(feature), clock.instant())) {
            metrics.llmLimited("user_limit");
            throw new LlmCallException(ErrorCode.LLM_USER_LIMIT, "LLM user quota exhausted", TOO_MANY_REQUESTS, 0);
        }
    }

    private static Long currentUserId() {
        try {
            return SecurityContextHelper.getCurrentUserId();
        } catch (UnauthorizedException e) {
            return null;
        }
    }
}
