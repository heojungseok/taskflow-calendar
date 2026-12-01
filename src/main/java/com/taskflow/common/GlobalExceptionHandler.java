package com.taskflow.common;

import com.taskflow.common.exception.BusinessException;
import com.taskflow.common.exception.ResourceNotFoundException;
import com.taskflow.common.exception.UnauthorizedException;
import com.taskflow.common.exception.ValidationException;
import java.util.stream.Collectors;
import lombok.extern.slf4j.Slf4j;
import org.springframework.beans.TypeMismatchException;
import org.springframework.http.HttpStatus;
import org.springframework.http.ResponseEntity;
import org.springframework.http.converter.HttpMessageNotReadableException;
import org.springframework.validation.FieldError;
import org.springframework.web.ErrorResponse;
import org.springframework.web.bind.MethodArgumentNotValidException;
import org.springframework.web.bind.annotation.ExceptionHandler;
import org.springframework.web.bind.annotation.RestControllerAdvice;

@Slf4j
@RestControllerAdvice
public class GlobalExceptionHandler {

    @ExceptionHandler(ResourceNotFoundException.class)
    public ResponseEntity<ApiResponse<Void>> handleResourceNotFound(ResourceNotFoundException e) {
        log.warn("Resource not found: {}", e.getMessage());
        return ResponseEntity.status(HttpStatus.NOT_FOUND).body(ApiResponse.error(e.getErrorCode(), e.getMessage()));
    }

    @ExceptionHandler(ValidationException.class)
    public ResponseEntity<ApiResponse<Void>> handleValidation(ValidationException e) {
        log.warn("Validation error: {}", e.getMessage());
        return ResponseEntity.status(HttpStatus.BAD_REQUEST).body(ApiResponse.error(e.getErrorCode(), e.getMessage()));
    }

    @ExceptionHandler(BusinessException.class)
    public ResponseEntity<ApiResponse<Void>> handleBusiness(BusinessException e) {
        log.warn("Business error: {} - {}", e.getErrorCode().getCode(), e.getMessage());

        HttpStatus status = determineHttpStatus(e.getErrorCode());

        return ResponseEntity.status(status).body(ApiResponse.error(e.getErrorCode(), e.getMessage()));
    }

    @ExceptionHandler(MethodArgumentNotValidException.class)
    public ResponseEntity<ApiResponse<Void>> handleMethodArgumentNotValid(MethodArgumentNotValidException e) {
        String message = e.getBindingResult().getFieldErrors().stream()
                .map(FieldError::getDefaultMessage)
                .collect(Collectors.joining(", "));

        log.warn("Validation failed: {}", message);

        return ResponseEntity.status(HttpStatus.BAD_REQUEST)
                .body(ApiResponse.error(ErrorCode.VALIDATION_ERROR, message));
    }

    @ExceptionHandler(HttpMessageNotReadableException.class)
    public ResponseEntity<ApiResponse<Void>> handleUnreadableBody(HttpMessageNotReadableException e) {
        log.warn(
                "Unreadable request body: {}",
                e.getMostSpecificCause().getClass().getSimpleName());
        return ResponseEntity.status(HttpStatus.BAD_REQUEST)
                .body(ApiResponse.error(ErrorCode.REQUEST_ERROR, "요청 본문을 읽을 수 없습니다"));
    }

    @ExceptionHandler(TypeMismatchException.class)
    public ResponseEntity<ApiResponse<Void>> handleTypeMismatch(TypeMismatchException e) {
        log.warn("Type mismatch: {}", e.getMessage());
        return ResponseEntity.status(HttpStatus.BAD_REQUEST)
                .body(ApiResponse.error(ErrorCode.REQUEST_ERROR, e.getMessage()));
    }

    @ExceptionHandler(Exception.class)
    public ResponseEntity<ApiResponse<Void>> handleGeneric(Exception e) {
        // 스프링 MVC 자체 예외(405, 404, 415, 잘못된 body, 타입 불일치...)는 ErrorResponse를 구현하고
        // 각자 올바른 상태 코드를 들고 있다. 여기서 걸러내지 않으면 전부 500으로 나간다.
        if (e instanceof ErrorResponse mvcError) {
            log.warn("Request error {}: {}", mvcError.getStatusCode(), e.getMessage());
            return ResponseEntity.status(mvcError.getStatusCode())
                    .body(ApiResponse.error(ErrorCode.REQUEST_ERROR, e.getMessage()));
        }

        log.error("Unexpected error", e);
        return ResponseEntity.status(HttpStatus.INTERNAL_SERVER_ERROR)
                .body(ApiResponse.error(ErrorCode.INTERNAL_SERVER_ERROR));
    }

    @ExceptionHandler(UnauthorizedException.class)
    public ResponseEntity<ApiResponse<?>> handleUnauthorized(UnauthorizedException e) {
        return ResponseEntity.status(HttpStatus.UNAUTHORIZED)
                .body(ApiResponse.error(ErrorCode.UNAUTHORIZED, e.getMessage()));
    }

    private HttpStatus determineHttpStatus(ErrorCode errorCode) {
        return switch (errorCode) {
            case TASK_STATUS_TRANSITION_NOT_ALLOWED, DEMO_RESOURCE_LIMIT -> HttpStatus.CONFLICT;
            case DEMO_MUTATION_LIMIT, DEMO_IP_LIMIT -> HttpStatus.TOO_MANY_REQUESTS;
            case VALIDATION_ERROR, SCHEDULE_INVALID, CALENDAR_SYNC_REQUIRES_DUE_AT -> HttpStatus.BAD_REQUEST;
            case DEMO_CAPACITY_REACHED, LLM_CONFIG_INVALID, LLM_UPSTREAM_TEMPORARY_FAILURE, LLM_TIMEOUT ->
                HttpStatus.SERVICE_UNAVAILABLE;
            case LLM_INVALID_RESPONSE -> HttpStatus.BAD_GATEWAY;
            case WEEKLY_SUMMARY_FORCE_LIVE_DISABLED -> HttpStatus.FORBIDDEN;
            default -> HttpStatus.BAD_REQUEST;
        };
    }
}
