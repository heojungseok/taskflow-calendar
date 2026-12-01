package com.taskflow.assistant.llm;

import static org.mockito.Mockito.mock;

import com.taskflow.observability.TaskFlowMetrics;
import java.time.Clock;

public final class LlmCallGates {

    private LlmCallGates() {}

    public static LlmCallGate unlimited() {
        LlmLimitProperties properties = LlmLimitProperties.defaults();
        return new LlmCallGate(
                mock(LlmUserQuota.class),
                new LlmConcurrencyLimiter(properties),
                properties,
                Clock.systemUTC(),
                mock(TaskFlowMetrics.class));
    }
}
