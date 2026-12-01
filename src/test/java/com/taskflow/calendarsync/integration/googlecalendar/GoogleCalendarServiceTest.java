package com.taskflow.calendarsync.integration.googlecalendar;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyString;
import static org.mockito.ArgumentMatchers.eq;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.verify;
import static org.mockito.Mockito.when;

import com.taskflow.calendarsync.outbox.CalendarOutbox;
import com.taskflow.calendarsync.outbox.CalendarOutboxService;
import com.taskflow.calendarsync.outbox.OutboxOpType;
import com.taskflow.calendarsync.outbox.OutboxStatus;
import com.taskflow.common.exception.NonRetryableIntegrationException;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskRepository;
import com.taskflow.planning.task.TaskStatus;
import java.time.LocalDateTime;
import java.util.Map;
import java.util.Optional;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.mockito.ArgumentCaptor;
import org.mockito.Mock;
import org.mockito.junit.jupiter.MockitoExtension;
import org.springframework.test.util.ReflectionTestUtils;
import org.springframework.transaction.PlatformTransactionManager;
import org.springframework.transaction.support.TransactionTemplate;
import tools.jackson.databind.ObjectMapper;

@ExtendWith(MockitoExtension.class)
class GoogleCalendarServiceTest {

    private static final Long USER_ID = 1L;
    private static final Long TASK_ID = 10L;

    @Mock
    private GoogleCalendarClient googleCalendarClient;

    @Mock
    private TaskRepository taskRepository;

    @Mock
    private ObjectMapper objectMapper;

    @Mock
    private CalendarOutboxService calendarOutboxService;

    private GoogleCalendarService googleCalendarService;

    @BeforeEach
    void setUp() {
        googleCalendarService = new GoogleCalendarService(
                googleCalendarClient,
                taskRepository,
                objectMapper,
                new TransactionTemplate(mock(PlatformTransactionManager.class)),
                calendarOutboxService);
    }

    @Test
    @DisplayName("UPSERT 생성 시 Task.startAt을 Google 이벤트 시작 시각으로 사용한다")
    void handle_upsertCreate_usesTaskStartAt() throws Exception {
        LocalDateTime startAt = LocalDateTime.of(2026, 3, 27, 9, 0);
        LocalDateTime dueAt = LocalDateTime.of(2026, 3, 29, 18, 0);
        Task task = taskWithSchedule(TASK_ID, startAt, dueAt, null);
        CalendarOutbox outbox = upsertOutbox(TASK_ID);

        when(objectMapper.readValue(eq(outbox.getPayload()), eq(Map.class))).thenReturn(payloadMap(TASK_ID, USER_ID));
        when(taskRepository.findByIdAndDeletedFalse(TASK_ID)).thenReturn(Optional.of(task));
        when(googleCalendarClient.createEvent(eq(USER_ID), org.mockito.ArgumentMatchers.any()))
                .thenReturn("new-event-id");
        when(taskRepository.updateCalendarEventIdOwnedBy(TASK_ID, "new-event-id", USER_ID))
                .thenReturn(1);

        googleCalendarService.handle(outbox);

        ArgumentCaptor<CalendarEventDto> captor = ArgumentCaptor.forClass(CalendarEventDto.class);
        verify(googleCalendarClient).createEvent(eq(USER_ID), captor.capture());
        CalendarEventDto sent = captor.getValue();

        assertEquals(startAt, sent.getStartAt());
        assertEquals(dueAt, sent.getEndAt());
        verify(calendarOutboxService, never()).enqueueDeleteOfCreatedEvent(any(), anyString(), any());
    }

    @Test
    @DisplayName("UPSERT 업데이트 시 startAt이 없으면 dueAt-1시간 fallback을 사용한다")
    void handle_upsertUpdate_fallbackWhenStartAtMissing() throws Exception {
        LocalDateTime dueAt = LocalDateTime.of(2026, 3, 29, 18, 0);
        Task task = taskWithSchedule(TASK_ID, null, dueAt, "event-123");
        CalendarOutbox outbox = upsertOutbox(TASK_ID);

        when(objectMapper.readValue(eq(outbox.getPayload()), eq(Map.class))).thenReturn(payloadMap(TASK_ID, USER_ID));
        when(taskRepository.findByIdAndDeletedFalse(TASK_ID)).thenReturn(Optional.of(task));

        googleCalendarService.handle(outbox);

        ArgumentCaptor<CalendarEventDto> captor = ArgumentCaptor.forClass(CalendarEventDto.class);
        verify(googleCalendarClient).updateEvent(eq(USER_ID), eq("event-123"), captor.capture());
        CalendarEventDto sent = captor.getValue();

        assertEquals(dueAt.minusHours(1), sent.getStartAt());
        assertEquals(dueAt, sent.getEndAt());
    }

    @Test
    @DisplayName("UPDATE가 404면 성공으로 삼키지 않고 이벤트를 새로 만들어 eventId를 갈아끼운다")
    void handle_upsertUpdate_whenEventGone_recreates() throws Exception {
        LocalDateTime dueAt = LocalDateTime.of(2026, 3, 29, 18, 0);
        Task task = taskWithSchedule(TASK_ID, null, dueAt, "stale-event");
        CalendarOutbox outbox = upsertOutbox(TASK_ID);

        when(objectMapper.readValue(eq(outbox.getPayload()), eq(Map.class))).thenReturn(payloadMap(TASK_ID, USER_ID));
        when(taskRepository.findByIdAndDeletedFalse(TASK_ID)).thenReturn(Optional.of(task));
        org.mockito.Mockito.doThrow(new NonRetryableIntegrationException("Calendar event not found", 404))
                .when(googleCalendarClient)
                .updateEvent(eq(USER_ID), eq("stale-event"), org.mockito.ArgumentMatchers.any());
        when(googleCalendarClient.createEvent(eq(USER_ID), org.mockito.ArgumentMatchers.any()))
                .thenReturn("fresh-event");

        googleCalendarService.handle(outbox);

        verify(googleCalendarClient).createEvent(eq(USER_ID), org.mockito.ArgumentMatchers.any());
        verify(taskRepository).updateCalendarEventIdOwnedBy(TASK_ID, "fresh-event", USER_ID);
    }

    @Test
    @DisplayName("UPDATE가 404 외의 NonRetryable이면 그대로 실패시킨다")
    void handle_upsertUpdate_otherNonRetryable_propagates() throws Exception {
        LocalDateTime dueAt = LocalDateTime.of(2026, 3, 29, 18, 0);
        Task task = taskWithSchedule(TASK_ID, null, dueAt, "event-123");
        CalendarOutbox outbox = upsertOutbox(TASK_ID);

        when(objectMapper.readValue(eq(outbox.getPayload()), eq(Map.class))).thenReturn(payloadMap(TASK_ID, USER_ID));
        when(taskRepository.findByIdAndDeletedFalse(TASK_ID)).thenReturn(Optional.of(task));
        org.mockito.Mockito.doThrow(new NonRetryableIntegrationException("Forbidden", 403))
                .when(googleCalendarClient)
                .updateEvent(eq(USER_ID), eq("event-123"), org.mockito.ArgumentMatchers.any());

        org.junit.jupiter.api.Assertions.assertThrows(
                NonRetryableIntegrationException.class, () -> googleCalendarService.handle(outbox));

        verify(googleCalendarClient, never()).createEvent(eq(USER_ID), org.mockito.ArgumentMatchers.any());
    }

    @Test
    @DisplayName("일정을 만드는 사이 Task가 삭제돼 eventId 저장이 0건이면, 방금 만든 일정을 지우는 DELETE를 적재한다")
    void handle_upsertCreate_whenTaskDeletedMeanwhile_enqueuesDeleteOfCreatedEvent() throws Exception {
        Task task = taskWithSchedule(TASK_ID, null, LocalDateTime.of(2026, 3, 29, 18, 0), null);
        CalendarOutbox outbox = upsertOutbox(TASK_ID);

        when(objectMapper.readValue(eq(outbox.getPayload()), eq(Map.class))).thenReturn(payloadMap(TASK_ID, USER_ID));
        when(taskRepository.findByIdAndDeletedFalse(TASK_ID)).thenReturn(Optional.of(task));
        when(googleCalendarClient.createEvent(eq(USER_ID), org.mockito.ArgumentMatchers.any()))
                .thenReturn("created-event");
        when(taskRepository.updateCalendarEventIdOwnedBy(TASK_ID, "created-event", USER_ID))
                .thenReturn(0);

        googleCalendarService.handle(outbox);

        verify(calendarOutboxService).enqueueDeleteOfCreatedEvent(TASK_ID, "created-event", USER_ID);
    }

    @Test
    @DisplayName("DELETE 처리 시 payload eventId 기준으로 Google 이벤트를 삭제한다")
    void handle_delete_callsDeleteEvent() throws Exception {
        CalendarOutbox outbox = deleteOutbox(TASK_ID);

        when(objectMapper.readValue(eq(outbox.getPayload()), eq(Map.class)))
                .thenReturn(payloadMap(TASK_ID, USER_ID, "event-123"));

        googleCalendarService.handle(outbox);

        verify(googleCalendarClient).deleteEvent(USER_ID, "event-123");
        verify(taskRepository, never()).findByIdAndDeletedFalse(TASK_ID);
    }

    @Test
    @DisplayName("DELETE payload에 eventId가 없으면 소유자 범위에서 Task의 최신 eventId를 다시 읽어 삭제한다")
    void handle_delete_withoutPayloadEventId_usesLatestTaskEventId() throws Exception {
        CalendarOutbox outbox = deleteOutbox(TASK_ID);

        when(objectMapper.readValue(eq(outbox.getPayload()), eq(Map.class)))
                .thenReturn(payloadMap(TASK_ID, USER_ID, null));
        when(taskRepository.findCalendarEventIdOwnedBy(TASK_ID, USER_ID)).thenReturn(Optional.of("late-event"));

        googleCalendarService.handle(outbox);

        verify(googleCalendarClient).deleteEvent(USER_ID, "late-event");
    }

    @Test
    @DisplayName("DELETE payload의 eventId와 Task의 최신 eventId가 다르면 둘 다 삭제한다")
    void handle_delete_whenPayloadEventIdIsStale_deletesBoth() throws Exception {
        CalendarOutbox outbox = deleteOutbox(TASK_ID);

        when(objectMapper.readValue(eq(outbox.getPayload()), eq(Map.class)))
                .thenReturn(payloadMap(TASK_ID, USER_ID, "stale-event"));
        when(taskRepository.findCalendarEventIdOwnedBy(TASK_ID, USER_ID)).thenReturn(Optional.of("fresh-event"));

        googleCalendarService.handle(outbox);

        verify(googleCalendarClient).deleteEvent(USER_ID, "stale-event");
        verify(googleCalendarClient).deleteEvent(USER_ID, "fresh-event");
    }

    @Test
    @DisplayName("UPSERT 시점에 동기화가 꺼진 Task가 eventId를 들고 있으면 그 일정을 삭제한다")
    void handle_upsert_whenSyncDisabledButEventLinked_deletesEvent() throws Exception {
        Project project = Project.of("Google Sync", 1L);
        Task task = Task.createTask(project, "꺼진 동기화", null, null, null, LocalDateTime.of(2026, 3, 29, 18, 0), false);
        setField(task, "id", TASK_ID);
        setField(task, "calendarEventId", "linked-event");
        CalendarOutbox outbox = upsertOutbox(TASK_ID);

        when(objectMapper.readValue(eq(outbox.getPayload()), eq(Map.class))).thenReturn(payloadMap(TASK_ID, USER_ID));
        when(taskRepository.findByIdAndDeletedFalse(TASK_ID)).thenReturn(Optional.of(task));

        googleCalendarService.handle(outbox);

        verify(googleCalendarClient).deleteEvent(USER_ID, "linked-event");
        verify(googleCalendarClient, never()).createEvent(eq(USER_ID), org.mockito.ArgumentMatchers.any());
    }

    @Test
    @DisplayName("DELETE 처리 시 payload와 Task 모두 eventId가 없으면 no-op 처리한다")
    void handle_delete_withoutEventId_isNoOp() throws Exception {
        CalendarOutbox outbox = deleteOutbox(TASK_ID);

        when(objectMapper.readValue(eq(outbox.getPayload()), eq(Map.class)))
                .thenReturn(payloadMap(TASK_ID, USER_ID, null));

        googleCalendarService.handle(outbox);

        verify(googleCalendarClient, never()).deleteEvent(eq(USER_ID), anyString());
        verify(taskRepository, never()).findByIdAndDeletedFalse(TASK_ID);
    }

    private CalendarOutbox upsertOutbox(Long taskId) {
        return CalendarOutbox.builder()
                .taskId(taskId)
                .opType(OutboxOpType.UPSERT)
                .status(OutboxStatus.PENDING)
                .payload("{\"taskId\":" + taskId + "}")
                .retryCount(0)
                .build();
    }

    private CalendarOutbox deleteOutbox(Long taskId) {
        return CalendarOutbox.builder()
                .taskId(taskId)
                .opType(OutboxOpType.DELETE)
                .status(OutboxStatus.PENDING)
                .payload("{\"taskId\":" + taskId + "}")
                .retryCount(0)
                .build();
    }

    private Map<String, Object> payloadMap(Long taskId, Long userId) {
        return payloadMap(taskId, userId, null);
    }

    private Map<String, Object> payloadMap(Long taskId, Long userId, String eventId) {
        Map<String, Object> payload = new java.util.HashMap<>();
        payload.put("taskId", taskId);
        payload.put("meta", Map.of("requestedByUserId", userId));
        if (eventId != null) {
            payload.put("event", Map.of("eventId", eventId));
        } else {
            payload.put("event", Map.of());
        }
        return payload;
    }

    private Task taskWithSchedule(Long id, LocalDateTime startAt, LocalDateTime dueAt, String eventId)
            throws Exception {
        Project project = Project.of("Google Sync", 1L);
        Task task = Task.createTask(project, "일정 테스트", "설명", null, startAt, dueAt, true);
        setField(task, "id", id);
        setField(task, "status", TaskStatus.IN_PROGRESS);
        if (eventId != null) {
            ReflectionTestUtils.setField(task, "calendarEventId", eventId);
        }
        return task;
    }

    private void setField(Object target, String fieldName, Object value) throws Exception {
        var field = target.getClass().getDeclaredField(fieldName);
        field.setAccessible(true);
        field.set(target, value);
    }
}
