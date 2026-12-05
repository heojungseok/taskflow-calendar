package com.taskflow.assistant.llm;

import jakarta.validation.constraints.Positive;
import java.time.Duration;
import java.util.Map;
import org.springframework.boot.context.properties.ConfigurationProperties;
import org.springframework.boot.context.properties.bind.DefaultValue;
import org.springframework.validation.annotation.Validated;

@Validated
@ConfigurationProperties("llm.limits")
public record LlmLimitProperties(
        @DefaultValue("20") @Positive int userBucketCapacity,
        @DefaultValue("4") @Positive double userRefillPerMinute,
        Map<LlmFeature, Integer> cost,
        @DefaultValue("4") @Positive int concurrency,
        @DefaultValue("3s") Duration searchIntentWait,
        @DefaultValue("10s") Duration defaultWait,
        @DefaultValue("2") @Positive int userConcurrency) {

    public LlmLimitProperties {
        cost = cost == null ? Map.of() : Map.copyOf(cost);
    }

    public static LlmLimitProperties defaults() {
        return new LlmLimitProperties(20, 4, Map.of(), 4, Duration.ofSeconds(3), Duration.ofSeconds(10), 2);
    }

    public int costOf(LlmFeature feature) {
        return cost.getOrDefault(feature, 1);
    }

    public Duration waitFor(LlmFeature feature) {
        return feature == LlmFeature.SEARCH_INTENT ? searchIntentWait : defaultWait;
    }
}
