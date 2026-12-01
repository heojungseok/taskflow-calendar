package com.taskflow.assistant.llm;

import java.time.Duration;
import java.util.Map;
import org.springframework.boot.context.properties.ConfigurationProperties;

@ConfigurationProperties("llm.limits")
public record LlmLimitProperties(
        int userBucketCapacity,
        double userRefillPerMinute,
        Map<LlmFeature, Integer> cost,
        int concurrency,
        Duration searchIntentWait,
        Duration defaultWait) {

    private static final int DEFAULT_CAPACITY = 20;
    private static final double DEFAULT_REFILL_PER_MINUTE = 4;
    private static final int DEFAULT_CONCURRENCY = 4;
    private static final Duration DEFAULT_SEARCH_INTENT_WAIT = Duration.ofSeconds(3);
    private static final Duration DEFAULT_WAIT = Duration.ofSeconds(10);

    public LlmLimitProperties {
        userBucketCapacity = userBucketCapacity == 0 ? DEFAULT_CAPACITY : userBucketCapacity;
        userRefillPerMinute = userRefillPerMinute == 0 ? DEFAULT_REFILL_PER_MINUTE : userRefillPerMinute;
        cost = cost == null ? Map.of() : Map.copyOf(cost);
        concurrency = concurrency == 0 ? DEFAULT_CONCURRENCY : concurrency;
        searchIntentWait = searchIntentWait == null ? DEFAULT_SEARCH_INTENT_WAIT : searchIntentWait;
        defaultWait = defaultWait == null ? DEFAULT_WAIT : defaultWait;
    }

    public static LlmLimitProperties defaults() {
        return new LlmLimitProperties(0, 0, null, 0, null, null);
    }

    public int costOf(LlmFeature feature) {
        return cost.getOrDefault(feature, 1);
    }

    public Duration waitFor(LlmFeature feature) {
        return feature == LlmFeature.SEARCH_INTENT ? searchIntentWait : defaultWait;
    }
}
