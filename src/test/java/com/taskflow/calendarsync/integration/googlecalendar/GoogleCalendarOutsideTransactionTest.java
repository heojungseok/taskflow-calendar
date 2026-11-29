package com.taskflow.calendarsync.integration.googlecalendar;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyLong;
import static org.mockito.ArgumentMatchers.anyString;
import static org.mockito.BDDMockito.willAnswer;

import com.taskflow.calendarsync.outbox.CalendarOutbox;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.planning.project.Project;
import com.taskflow.planning.project.ProjectRepository;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskRepository;
import jakarta.persistence.EntityManagerFactory;
import java.time.LocalDateTime;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;
import javax.sql.DataSource;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.test.context.bean.override.mockito.MockitoBean;
import org.springframework.transaction.support.TransactionSynchronizationManager;

@SpringBootTest(properties = {"outbox.worker.enabled=false"})
class GoogleCalendarOutsideTransactionTest {

    @Autowired
    private GoogleCalendarService calendarService;

    @MockitoBean
    private GoogleCalendarClient googleCalendarClient;

    @Autowired
    private UserRepository userRepository;

    @Autowired
    private ProjectRepository projectRepository;

    @Autowired
    private TaskRepository taskRepository;

    @Autowired
    private DataSource dataSource;

    @Autowired
    private EntityManagerFactory entityManagerFactory;

    private final AtomicBoolean transactionActive = new AtomicBoolean(true);
    private final AtomicReference<Object> connection = new AtomicReference<>("unset");
    private final AtomicReference<Object> entityManager = new AtomicReference<>("unset");

    private User user;
    private Project project;

    @BeforeEach
    void setUp() {
        user = userRepository.saveAndFlush(
                User.createGoogleUser("calendar-tx-" + UUID.randomUUID() + "@example.test", "Calendar Tx"));
        project = projectRepository.saveAndFlush(Project.of("캘린더 트랜잭션", user.getId()));
    }

    @AfterEach
    void cleanUp() {
        taskRepository.findAll().stream()
                .filter(task -> task.getProject().getId().equals(project.getId()))
                .forEach(taskRepository::delete);
        projectRepository.deleteById(project.getId());
        userRepository.deleteById(user.getId());
    }

    @Test
    @DisplayName("이벤트 생성은 Google을 부르는 동안 트랜잭션도 커넥션도 잡혀 있지 않고, 끝나면 eventId가 Task에 저장된다")
    void createEventOutsideTransaction() {
        Task task = saveTask(null);
        willAnswer(invocation -> {
                    captureState();
                    return "new-event";
                })
                .given(googleCalendarClient)
                .createEvent(anyLong(), any());

        calendarService.handle(upsertOutbox(task));

        assertNothingHeld();
        assertThat(taskRepository.findById(task.getId()).orElseThrow().getCalendarEventId())
                .isEqualTo("new-event");
    }

    @Test
    @DisplayName("이벤트 수정은 Google을 부르는 동안 트랜잭션도 커넥션도 잡혀 있지 않다")
    void updateEventOutsideTransaction() {
        Task task = saveTask("existing-event");
        willAnswer(invocation -> {
                    captureState();
                    return null;
                })
                .given(googleCalendarClient)
                .updateEvent(anyLong(), anyString(), any());

        calendarService.handle(upsertOutbox(task));

        assertNothingHeld();
    }

    @Test
    @DisplayName("이벤트 삭제는 Google을 부르는 동안 트랜잭션도 커넥션도 잡혀 있지 않다")
    void deleteEventOutsideTransaction() {
        Task task = saveTask("existing-event");
        willAnswer(invocation -> {
                    captureState();
                    return null;
                })
                .given(googleCalendarClient)
                .deleteEvent(anyLong(), anyString());

        calendarService.handle(CalendarOutbox.forDelete(task.getId(), payload(task, "DELETE")));

        assertNothingHeld();
    }

    private Task saveTask(String eventId) {
        Task task = Task.createTask(
                project, "일정 확인", "설명", null, null, LocalDateTime.now().plusDays(1), true);
        task.setCalendarEventId(eventId);
        return taskRepository.saveAndFlush(task);
    }

    private CalendarOutbox upsertOutbox(Task task) {
        return CalendarOutbox.forUpsert(task.getId(), payload(task, "UPSERT"));
    }

    private String payload(Task task, String opType) {
        String eventId = task.getCalendarEventId() == null ? "null" : "\"" + task.getCalendarEventId() + "\"";
        return """
                {"taskId":%d,"opType":"%s","event":{"eventId":%s},"meta":{"requestedByUserId":%d}}""".formatted(task.getId(), opType, eventId, user.getId());
    }

    private void captureState() {
        transactionActive.set(TransactionSynchronizationManager.isActualTransactionActive());
        connection.set(TransactionSynchronizationManager.getResource(dataSource));
        entityManager.set(TransactionSynchronizationManager.getResource(entityManagerFactory));
    }

    private void assertNothingHeld() {
        assertThat(transactionActive.get()).isFalse();
        assertThat(connection.get()).isNull();
        assertThat(entityManager.get()).isNull();
    }
}
