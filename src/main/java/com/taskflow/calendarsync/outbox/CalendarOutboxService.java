package com.taskflow.calendarsync.outbox;

import com.taskflow.identity.security.SecurityContextHelper;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskStatus;
import java.time.LocalDateTime;
import java.time.ZoneOffset;
import java.util.Collection;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.stream.Collectors;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import tools.jackson.core.JacksonException;
import tools.jackson.databind.ObjectMapper;

@Service
@RequiredArgsConstructor
@Transactional(readOnly = true)
@Slf4j
public class CalendarOutboxService {
    private static final int DEFAULT_EVENT_DURATION_HOURS = 1;
    private static final int MAX_LIST_SIZE = 100;

    private final CalendarOutboxRepository outboxRepository;
    private final ObjectMapper objectMapper;

    // 1. UPSERT 적재
    @Transactional
    public void enqueueUpsert(Task task) {
        // ✅ Rule A-1: PENDING DELETE 제거 (도메인 충돌 해소)
        int deletedDeletes = outboxRepository.deleteByTaskIdAndStatusAndOpType(
                task.getId(), OutboxStatus.PENDING, OutboxOpType.DELETE);
        if (deletedDeletes > 0) {
            log.debug("Task {} - UPSERT 적재 시 {}개 PENDING DELETE 제거 (충돌 해소)", task.getId(), deletedDeletes);
        }

        // ✅ Rule A-2: PENDING UPSERT 제거 (최신 1개만 유지)
        int deletedUpserts = outboxRepository.deleteByTaskIdAndStatusAndOpType(
                task.getId(), OutboxStatus.PENDING, OutboxOpType.UPSERT);
        if (deletedUpserts > 0) {
            log.debug("Task {} - Coalescing: {}개 PENDING UPSERT 제거", task.getId(), deletedUpserts);
        }

        // 새 UPSERT 적재
        String payload = buildUpsertPayload(task);
        CalendarOutbox outbox = CalendarOutbox.forUpsert(task.getId(), payload);
        outboxRepository.save(outbox);
    }

    // 2. DELETE 적재
    @Transactional
    public void enqueueDelete(Task task) {
        // 1.PENDING UPSERT 전체 삭제
        int deletedUpserts = outboxRepository.deleteByTaskIdAndStatusAndOpType(
                task.getId(), OutboxStatus.PENDING, OutboxOpType.UPSERT);
        if (deletedUpserts > 0) {
            log.debug("Task {} - DELETE 적재 시 {}개 PENDING UPSERT 제거", task.getId(), deletedUpserts);
        }
        // 2. PENDING DELETE 확인
        boolean exists = outboxRepository.existsByTaskIdAndStatusAndOpType(
                task.getId(), OutboxStatus.PENDING, OutboxOpType.DELETE);

        if (exists) {
            return; // 있다면 skip
        }

        // 3. Payload 생성
        String payload =
                buildDeletePayload(task.getId(), task.getCalendarEventId(), SecurityContextHelper.getCurrentUserId());

        // 5. DELETE 저장
        CalendarOutbox outbox = CalendarOutbox.forDelete(task.getId(), payload);

        outboxRepository.save(outbox);
    }

    @Transactional
    public void enqueueDeleteOfCreatedEvent(Long taskId, String eventId, Long userId) {
        outboxRepository.save(CalendarOutbox.forDelete(taskId, buildDeletePayload(taskId, eventId, userId)));
    }

    // 3. 상태 변경
    @Transactional
    public void markSuccess(Long outboxId) {
        CalendarOutbox outbox = outboxRepository
                .findById(outboxId)
                .orElseThrow(() -> new IllegalArgumentException("Outbox not found: " + outboxId));

        outbox.markAsSuccess();
    }

    @Transactional
    public void markForRetry(Long outboxId, String errorMessage) {
        CalendarOutbox outbox = outboxRepository
                .findById(outboxId)
                .orElseThrow(() -> new IllegalArgumentException("Outbox not found: " + outboxId));

        // Backoff 계산
        LocalDateTime nextRetry = calculateNextRetry(outbox.getRetryCount());

        outbox.markForRetry(errorMessage, nextRetry);
    }

    @Transactional
    public void markFailed(Long outboxId, String errorMessage) {
        CalendarOutbox outbox = outboxRepository
                .findById(outboxId)
                .orElseThrow(() -> new IllegalArgumentException("Outbox not found: " + outboxId));

        outbox.markAsFailed(errorMessage);
    }

    @Transactional
    public void markSkipped(Long outboxId, String reason) {
        CalendarOutbox outbox = outboxRepository
                .findById(outboxId)
                .orElseThrow(() -> new IllegalArgumentException("Outbox not found: " + outboxId));

        outbox.markAsSkipped(reason);
    }

    @Transactional
    public boolean claimProcessing(Long outboxId, LocalDateTime leaseTimeout) {
        int updated = outboxRepository.claimForProcessing(outboxId, LocalDateTime.now(ZoneOffset.UTC), leaseTimeout);
        return updated == 1; // ✅ 선점 성공 여부 명확!
    }

    /**
     * Outbox 목록 조회 (필터링)
     */
    public List<CalendarOutbox> listOutboxes(Long userId, OutboxStatus status, Long taskId) {
        return outboxRepository.findOwnedBy(userId, status == null ? null : status.name(), taskId, MAX_LIST_SIZE);
    }

    /**
     * Task별 최신 Outbox 조회
     */
    public Optional<CalendarOutbox> findLatestByTaskId(Long taskId) {
        return outboxRepository.findTopByTaskIdOrderByCreatedAtDesc(taskId);
    }

    /**
     * Task 묶음의 최신 Outbox를 한 번에 조회한다. 키는 taskId다.
     * 빈 목록이면 쿼리를 보내지 않는다 — 네이티브 IN ()은 문법 오류다.
     */
    public Map<Long, CalendarOutbox> findLatestByTaskIds(Collection<Long> taskIds) {
        if (taskIds == null || taskIds.isEmpty()) {
            return Map.of();
        }

        return outboxRepository.findLatestByTaskIdIn(taskIds).stream()
                .collect(Collectors.toMap(CalendarOutbox::getTaskId, outbox -> outbox));
    }

    /**
     * Task별 마지막 SUCCESS Outbox 조회
     */
    public Optional<CalendarOutbox> findLastSuccessByTaskId(Long taskId) {
        return outboxRepository.findTopByTaskIdAndStatusOrderByUpdatedAtDesc(taskId, OutboxStatus.SUCCESS);
    }

    /**
     * Outbox 단건 조회
     */
    public CalendarOutbox getOutbox(Long outboxId, Long userId) {
        return outboxRepository
                .findOwnedById(outboxId, userId)
                .orElseThrow(() -> new IllegalArgumentException("Outbox not found: " + outboxId));
    }

    /**
     * Outbox payload에서 userId 추출
     * payload 구조: { "meta": { "requestedByUserId": 1 } }
     */
    public Long extractUserIdFromPayload(CalendarOutbox outbox) {
        try {
            Map<String, Object> payload = objectMapper.readValue(outbox.getPayload(), Map.class);
            Map<String, Object> meta = (Map<String, Object>) payload.get("meta");
            Number userId = (Number) meta.get("requestedByUserId");
            return userId.longValue();
        } catch (Exception e) {
            throw new IllegalStateException("Outbox payload에서 userId 추출 실패. outboxId=" + outbox.getId(), e);
        }
    }

    private String buildUpsertPayload(Task task) {
        Map<String, Object> payload = new HashMap<>();
        payload.put("version", 1);
        payload.put("taskId", task.getId());
        payload.put("opType", "UPSERT");

        Map<String, Object> event = new HashMap<>();
        event.put("eventId", task.getCalendarEventId());
        event.put("title", formatTitle(task));
        event.put("description", task.getDescription());
        event.put("startAt", resolveEventStartAt(task).toString());
        event.put("endAt", task.getDueAt().toString());
        payload.put("event", event);

        Map<String, Object> meta = new HashMap<>();
        meta.put("requestedAt", LocalDateTime.now(ZoneOffset.UTC).toString());
        meta.put("requestedByUserId", SecurityContextHelper.getCurrentUserId());
        payload.put("meta", meta);

        try {
            return objectMapper.writeValueAsString(payload);
        } catch (JacksonException e) {
            throw new RuntimeException("Payload 생성 실패", e);
        }
    }

    private String buildDeletePayload(Long taskId, String eventId, Long userId) {
        Map<String, Object> payload = new HashMap<>();
        payload.put("version", 1);
        payload.put("taskId", taskId);
        payload.put("opType", "DELETE");

        Map<String, Object> event = new HashMap<>();
        event.put("eventId", eventId);
        payload.put("event", event);

        // meta는 UPSERT와 동일
        Map<String, Object> meta = new HashMap<>();
        meta.put("requestedAt", LocalDateTime.now(ZoneOffset.UTC).toString());
        meta.put("requestedByUserId", userId);
        payload.put("meta", meta);

        try {
            return objectMapper.writeValueAsString(payload);
        } catch (JacksonException e) {
            throw new RuntimeException("Payload 생성 실패", e);
        }
    }

    private String formatTitle(Task task) {
        // DONE 상태면 [DONE] prefix
        if (TaskStatus.DONE.equals(task.getStatus())) {
            return "[DONE] " + task.getTitle();
        }
        return task.getTitle();
    }

    private LocalDateTime resolveEventStartAt(Task task) {
        if (task.getStartAt() != null) {
            return task.getStartAt();
        }
        return task.getDueAt().minusHours(DEFAULT_EVENT_DURATION_HOURS);
    }

    private LocalDateTime calculateNextRetry(int retryCount) {
        LocalDateTime now = LocalDateTime.now(ZoneOffset.UTC);

        return switch (retryCount) {
            case 0 -> now.plusMinutes(1);
            case 1 -> now.plusMinutes(5);
            case 2 -> now.plusMinutes(15);
            case 3 -> now.plusHours(1);
            case 4 -> now.plusHours(6);
            case 5 -> now.plusHours(24);
            default ->
                // maxRetry 초과
                null;
        };
    }
}
