package com.taskflow.assistant.llm;

import com.taskflow.common.ErrorCode;
import com.taskflow.common.exception.UnauthorizedException;
import com.taskflow.identity.security.SecurityContextHelper;
import com.taskflow.observability.TaskFlowMetrics;
import java.time.Clock;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.Supplier;
import org.springframework.stereotype.Component;

@Component
public class LlmCallGate {

    private static final int FORBIDDEN = 403;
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
        AtomicBoolean entered = new AtomicBoolean();
        Long userId = currentUserId();
        LlmTier tier = tierOf(feature, userId);
        try {
            return limiter.run(feature, userId, tier, () -> {
                entered.set(true);
                consumeUserQuota(feature, userId, tier);
                return call.get();
            });
        } catch (LlmCallException e) {
            if (!entered.get() && e.getErrorCode() == ErrorCode.LLM_BUSY) {
                String reason = e instanceof LlmUserBusyException ? "user_busy" : "busy";
                metrics.llmLimited(reason, featureTag(feature));
            }
            throw e;
        }
    }

    private LlmTier tierOf(LlmFeature feature, Long userId) {
        if (userId == null || SecurityContextHelper.isCurrentUserLiveAi()) {
            return LlmTier.GOOGLE;
        }
        if (SecurityContextHelper.isCurrentUserDemoAi()) {
            return LlmTier.DEMO;
        }
        metrics.llmLimited("not_permitted", featureTag(feature));
        throw new LlmCallException(ErrorCode.LLM_NOT_PERMITTED, "LLM authority missing", FORBIDDEN, 0);
    }

    private void consumeUserQuota(LlmFeature feature, Long userId, LlmTier tier) {
        if (userId == null) {
            return;
        }
        if (!quota.tryConsume(userId, tier, properties.costOf(feature), clock.instant())) {
            metrics.llmLimited("user_limit", featureTag(feature));
            throw new LlmCallException(ErrorCode.LLM_USER_LIMIT, "LLM user quota exhausted", TOO_MANY_REQUESTS, 0);
        }
    }

    private static String featureTag(LlmFeature feature) {
        return feature.name().toLowerCase(Locale.ROOT);
    }

    private static Long currentUserId() {
        try {
            return SecurityContextHelper.getCurrentUserId();
        } catch (UnauthorizedException e) {
            return null;
        }
    }
}
