package com.taskflow.assistant.llm;

import com.taskflow.common.ErrorCode;

public class LlmUserBusyException extends LlmCallException {

    public LlmUserBusyException(long latencyMs) {
        super(ErrorCode.LLM_BUSY, "LLM user concurrency limit reached", 503, latencyMs);
    }
}
