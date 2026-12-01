package com.taskflow.assistant.llm;

import com.taskflow.common.ErrorCode;
import com.taskflow.common.exception.BusinessException;

/** LLM 호출 실패. statusCode가 0이면 응답을 받기 전에 실패했다(타임아웃, 연결 실패, 인터럽트). */
public class LlmCallException extends BusinessException {

    private final int statusCode;
    private final long latencyMs;

    public LlmCallException(ErrorCode errorCode, String message, int statusCode, long latencyMs) {
        super(errorCode, message);
        this.statusCode = statusCode;
        this.latencyMs = latencyMs;
    }

    /** 다시 시도하거나 저장된 결과로 대신할 만한 실패인가. 설정 오류(4xx)는 아니다. */
    public boolean isTemporary() {
        if (getErrorCode() == ErrorCode.LLM_CONFIG_INVALID) {
            return false;
        }
        return statusCode == 0 || statusCode == 429 || statusCode >= 500;
    }

    public int getStatusCode() {
        return statusCode;
    }

    public long getLatencyMs() {
        return latencyMs;
    }
}
