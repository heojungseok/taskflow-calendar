package com.taskflow.observability;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import com.taskflow.assistant.search.exception.TaskSearchGenerationException;
import com.taskflow.common.ErrorCode;
import io.micrometer.core.instrument.simple.SimpleMeterRegistry;
import io.micrometer.prometheusmetrics.PrometheusConfig;
import io.micrometer.prometheusmetrics.PrometheusMeterRegistry;
import org.junit.jupiter.api.Test;

class TaskFlowMetricsTest {

    @Test
    void observesEachLlmCallExactlyOnce() {
        SimpleMeterRegistry registry = new SimpleMeterRegistry();
        TaskFlowMetrics metrics = new TaskFlowMetrics(registry);

        assertThat(metrics.observeLlmCall("weekly_summary", "ollama", () -> "ok"))
                .isEqualTo("ok");
        assertThatThrownBy(() -> metrics.observeLlmCall("embedding", "ollama", () -> {
                    throw new TaskSearchGenerationException(ErrorCode.LLM_TIMEOUT, "timeout");
                }))
                .isInstanceOf(TaskSearchGenerationException.class);

        assertThat(registry.get("taskflow_llm_calls_total")
                        .tags(
                                "feature",
                                "weekly_summary",
                                "provider",
                                "ollama",
                                "outcome",
                                "success",
                                "error_code",
                                "none")
                        .counter()
                        .count())
                .isEqualTo(1);
        assertThat(registry.get("taskflow_llm_calls_total")
                        .tags(
                                "feature",
                                "embedding",
                                "provider",
                                "ollama",
                                "outcome",
                                "failure",
                                "error_code",
                                "LLM_TIMEOUT")
                        .counter()
                        .count())
                .isEqualTo(1);
        assertThat(registry.get("taskflow_llm_calls")
                        .tags("feature", "weekly_summary", "provider", "ollama")
                        .timer()
                        .count())
                .isEqualTo(1);
        assertThat(registry.get("taskflow_llm_calls")
                        .tags("feature", "embedding", "provider", "ollama")
                        .timer()
                        .count())
                .isEqualTo(1);
    }

    @Test
    void exposesPrometheusNativeDemoTaskCounterNameForRelabeling() {
        PrometheusMeterRegistry registry = new PrometheusMeterRegistry(PrometheusConfig.DEFAULT);
        TaskFlowMetrics metrics = new TaskFlowMetrics(registry);

        metrics.demoTaskCreated();

        assertThat(registry.scrape()).contains("\ndemo_task_creations_total ");
    }

    @Test
    void recordsBoundedCountersAndGauges() {
        SimpleMeterRegistry registry = new SimpleMeterRegistry();
        TaskFlowMetrics metrics = new TaskFlowMetrics(registry);

        assertThat(registry.get("taskflow_google_users_registered").gauge().value())
                .isNaN();
        assertThat(registry.get("taskflow_google_users_created_24h").gauge().value())
                .isNaN();
        assertThat(registry.get("taskflow_demo_sessions_active").gauge().value())
                .isNaN();

        metrics.demoSessionStarted();
        metrics.demoTaskCreated();
        metrics.demoUserExpired();
        metrics.demoCleanupFailed();
        metrics.outboxProcessed("skipped", "no_google_link");
        metrics.setOldestExpiredAgeSeconds(42);
        metrics.setUserCounts(12, 3, 5);

        assertThat(registry.get("demo_sessions_started_total").counter().count())
                .isEqualTo(1);
        assertThat(registry.get("demo_task_creations_total").counter().count()).isEqualTo(1);
        assertThat(registry.get("demo_users_expired_total").counter().count()).isEqualTo(1);
        assertThat(registry.get("demo_cleanup_failures_total").counter().count())
                .isEqualTo(1);
        assertThat(registry.get("outbox_processed_total")
                        .tag("outcome", "skipped")
                        .tag("reason", "no_google_link")
                        .counter()
                        .count())
                .isEqualTo(1);
        assertThat(registry.get("demo_oldest_expired_age_seconds").gauge().value())
                .isEqualTo(42);
        assertThat(registry.get("taskflow_google_users_registered").gauge().value())
                .isEqualTo(12);
        assertThat(registry.get("taskflow_google_users_created_24h").gauge().value())
                .isEqualTo(3);
        assertThat(registry.get("taskflow_demo_sessions_active").gauge().value())
                .isEqualTo(5);
    }

    @org.junit.jupiter.params.ParameterizedTest
    @org.junit.jupiter.params.provider.ValueSource(strings = {"LLM_USER_LIMIT", "LLM_BUSY"})
    @org.junit.jupiter.api.DisplayName("한도 거절은 실패가 아니라 limited로 세고 지연 시간에 넣지 않는다")
    void limitRejectionsAreNotFailures(String code) {
        SimpleMeterRegistry registry = new SimpleMeterRegistry();
        TaskFlowMetrics metrics = new TaskFlowMetrics(registry);

        assertThatThrownBy(() -> metrics.observeLlmCall("weekly_summary", "ollama", () -> {
                    throw new TaskSearchGenerationException(ErrorCode.valueOf(code), "limited");
                }))
                .isInstanceOf(TaskSearchGenerationException.class);

        assertThat(registry.get("taskflow_llm_calls_total")
                        .tags("outcome", "limited", "error_code", code)
                        .counter()
                        .count())
                .isEqualTo(1.0);
        assertThat(registry.find("taskflow_llm_calls").timer()).isNull();
    }
}
