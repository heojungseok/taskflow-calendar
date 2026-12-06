package com.taskflow.observability;

import com.taskflow.common.ErrorCode;
import com.taskflow.common.exception.BusinessException;
import io.micrometer.core.instrument.Counter;
import io.micrometer.core.instrument.Gauge;
import io.micrometer.core.instrument.MeterRegistry;
import java.util.List;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.Supplier;
import org.springframework.stereotype.Component;

@Component
public class TaskFlowMetrics {

    private static final String LLM_PROVIDER = "ollama";
    private static final List<String> LLM_FEATURES =
            List.of("weekly_summary", "recommendation", "search_intent", "embedding");
    private static final List<String> LLM_GATE_FEATURES = List.of("weekly_summary", "recommendation", "search_intent");
    private static final List<String> LLM_GATE_REASONS = List.of("busy", "user_busy", "user_limit", "not_permitted");
    private static final List<String> LLM_FAILURE_CODES = List.of(
            ErrorCode.LLM_TIMEOUT.getCode(),
            ErrorCode.LLM_UPSTREAM_TEMPORARY_FAILURE.getCode(),
            ErrorCode.LLM_CONFIG_INVALID.getCode(),
            ErrorCode.LLM_INVALID_RESPONSE.getCode(),
            "UNCLASSIFIED");
    private static final List<String> LLM_LIMITED_CODES =
            List.of(ErrorCode.LLM_BUSY.getCode(), ErrorCode.LLM_USER_LIMIT.getCode());

    private final MeterRegistry registry;
    private final Counter demoSessionsStarted;
    private final Counter demoCapacityRejected;
    private final Counter demoIpLimitRejected;
    private final Counter demoIpLimiterErrors;
    private final Counter demoUsersExpired;
    private final Counter demoCleanupFailures;
    private final Counter demoTasksCreated;
    private final AtomicLong oldestExpiredAgeSeconds = new AtomicLong();
    private final AtomicLong googleUsersRegistered = new AtomicLong(-1);
    private final AtomicLong googleUsersCreated24h = new AtomicLong(-1);
    private final AtomicLong demoSessionsActive = new AtomicLong(-1);

    public TaskFlowMetrics(MeterRegistry registry) {
        this.registry = registry;
        this.demoSessionsStarted = registry.counter("demo_sessions_started_total");
        this.demoCapacityRejected = registry.counter("taskflow_demo_capacity_rejected_total");
        this.demoIpLimitRejected = registry.counter("taskflow_demo_ip_limit_rejected_total");
        this.demoIpLimiterErrors = registry.counter("taskflow_demo_ip_limiter_errors_total");
        this.demoUsersExpired = registry.counter("demo_users_expired_total");
        this.demoCleanupFailures = registry.counter("demo_cleanup_failures_total");
        this.demoTasksCreated = registry.counter("demo_task_creations_total");
        registerLlmCountersAtZero();
        Gauge.builder("demo_oldest_expired_age_seconds", oldestExpiredAgeSeconds, AtomicLong::get)
                .register(registry);
        Gauge.builder(
                        "taskflow_google_users_registered",
                        googleUsersRegistered,
                        value -> value.get() < 0 ? Double.NaN : value.get())
                .register(registry);
        Gauge.builder(
                        "taskflow_google_users_created_24h",
                        googleUsersCreated24h,
                        value -> value.get() < 0 ? Double.NaN : value.get())
                .register(registry);
        Gauge.builder(
                        "taskflow_demo_sessions_active",
                        demoSessionsActive,
                        value -> value.get() < 0 ? Double.NaN : value.get())
                .register(registry);
    }

    private void registerLlmCountersAtZero() {
        for (String feature : LLM_FEATURES) {
            llmCallCounter(feature, LLM_PROVIDER, "success", "none");
            LLM_FAILURE_CODES.forEach(code -> llmCallCounter(feature, LLM_PROVIDER, "failure", code));
            LLM_LIMITED_CODES.forEach(code -> llmCallCounter(feature, LLM_PROVIDER, "limited", code));
        }
        for (String feature : LLM_GATE_FEATURES) {
            LLM_GATE_REASONS.forEach(
                    reason -> registry.counter("taskflow_llm_limited_total", "reason", reason, "feature", feature));
        }
    }

    private Counter llmCallCounter(String feature, String provider, String outcome, String errorCode) {
        return registry.counter(
                "taskflow_llm_calls_total",
                "feature",
                feature,
                "provider",
                provider,
                "outcome",
                outcome,
                "error_code",
                errorCode);
    }

    public void demoSessionStarted() {
        demoSessionsStarted.increment();
    }

    public void demoCapacityRejected() {
        demoCapacityRejected.increment();
    }

    public void demoIpLimitRejected() {
        demoIpLimitRejected.increment();
    }

    public void demoIpLimiterUnavailable() {
        demoIpLimiterErrors.increment();
    }

    public void llmLimited(String reason) {
        registry.counter("taskflow_llm_limited_total", "reason", reason).increment();
    }

    public void usageLimited(String provider, String kind) {
        registry.counter("taskflow_usage_limited_total", "provider", provider, "kind", kind)
                .increment();
    }

    public void llmLimited(String reason, String feature) {
        registry.counter("taskflow_llm_limited_total", "reason", reason, "feature", feature)
                .increment();
    }

    public void rateLimiterUnavailable(String limiter) {
        registry.counter("taskflow_rate_limiter_unavailable_total", "limiter", limiter)
                .increment();
    }

    public void demoUserExpired() {
        demoUsersExpired.increment();
    }

    public void demoCleanupFailed() {
        demoCleanupFailures.increment();
    }

    public void demoTaskCreated() {
        demoTasksCreated.increment();
    }

    public void outboxProcessed(String outcome, String reason) {
        registry.counter("outbox_processed_total", "outcome", outcome, "reason", reason)
                .increment();
    }

    public <T> T observeLlmCall(String feature, String provider, Supplier<T> call) {
        long startedAt = System.nanoTime();
        String outcome = "success";
        String errorCode = "none";
        boolean limited = false;
        try {
            return call.get();
        } catch (BusinessException e) {
            limited = e.getErrorCode() == ErrorCode.LLM_USER_LIMIT || e.getErrorCode() == ErrorCode.LLM_BUSY;
            outcome = limited ? "limited" : "failure";
            errorCode = e.getErrorCode().getCode();
            throw e;
        } catch (RuntimeException e) {
            outcome = "failure";
            errorCode = "UNCLASSIFIED";
            throw e;
        } finally {
            llmCallCounter(feature, provider, outcome, errorCode).increment();
            if (!limited) {
                registry.timer("taskflow_llm_calls", "feature", feature, "provider", provider)
                        .record(System.nanoTime() - startedAt, TimeUnit.NANOSECONDS);
            }
        }
    }

    public void setOldestExpiredAgeSeconds(long seconds) {
        oldestExpiredAgeSeconds.set(Math.max(0, seconds));
    }

    public void setUserCounts(long googleRegistered, long googleCreated24h, long demoActive) {
        googleUsersRegistered.set(Math.max(0, googleRegistered));
        googleUsersCreated24h.set(Math.max(0, googleCreated24h));
        demoSessionsActive.set(Math.max(0, demoActive));
    }
}
