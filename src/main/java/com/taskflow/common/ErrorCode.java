package com.taskflow.common;

public enum ErrorCode {

    // Validation
    VALIDATION_ERROR("VALIDATION_ERROR", "Invalid input"),

    // Business rules
    SCHEDULE_INVALID("SCHEDULE_INVALID", "Start time must be before due time"),
    CALENDAR_SYNC_REQUIRES_DUE_AT("CALENDAR_SYNC_REQUIRES_DUE_AT", "Calendar sync requires due date"),
    TASK_STATUS_TRANSITION_NOT_ALLOWED("TASK_STATUS_TRANSITION_NOT_ALLOWED", "Status transition not allowed"),
    DUPLICATE_EMAIL("DUPLICATE_EMAIL", "Duplicate email"),
    RESOURCE_LIMIT("RESOURCE_LIMIT", "Resource limit reached"),
    MUTATION_LIMIT("MUTATION_LIMIT", "Mutation limit reached"),
    DEMO_CAPACITY_REACHED("DEMO_CAPACITY_REACHED", "Demo capacity reached"),
    DEMO_IP_LIMIT("DEMO_IP_LIMIT", "Demo sessions per IP limit reached"),

    // Not found
    TASK_NOT_FOUND("TASK_NOT_FOUND", "Task not found"),
    PROJECT_NOT_FOUND("PROJECT_NOT_FOUND", "Project not found"),
    USER_NOT_FOUND("USER_NOT_FOUND", "User not found"),

    // OAuth
    EMAIL_NOT_VERIFIED("EMAIL_NOT_VERIFIED", "Google 이메일 인증이 필요합니다"),
    INVALID_OAUTH_STATE("INVALID_OAUTH_STATE", "OAuth 상태가 유효하지 않습니다"),

    // Weekly summary / LLM
    LLM_CONFIG_INVALID("LLM_CONFIG_INVALID", "LLM configuration is invalid"),
    LLM_UPSTREAM_TEMPORARY_FAILURE("LLM_UPSTREAM_TEMPORARY_FAILURE", "LLM temporary failure"),
    LLM_TIMEOUT("LLM_TIMEOUT", "LLM request timed out"),
    LLM_USER_LIMIT("LLM_USER_LIMIT", "LLM call limit reached"),
    LLM_BUSY("LLM_BUSY", "LLM is busy"),
    LLM_NOT_PERMITTED("LLM_NOT_PERMITTED", "LLM is not available for this account"),
    LLM_INVALID_RESPONSE("LLM_INVALID_RESPONSE", "LLM response was invalid"),
    WEEKLY_SUMMARY_FORCE_LIVE_DISABLED("WEEKLY_SUMMARY_FORCE_LIVE_DISABLED", "forceLive is disabled"),

    // Generic
    REQUEST_ERROR("REQUEST_ERROR", "Invalid request"),
    INTERNAL_SERVER_ERROR("INTERNAL_SERVER_ERROR", "Internal server error"),
    UNAUTHORIZED("UNAUTHORIZED", "Unauthorized");

    private final String code;
    private final String message;

    ErrorCode(String code, String message) {
        this.code = code;
        this.message = message;
    }

    public String getCode() {
        return code;
    }

    public String getMessage() {
        return message;
    }
}
