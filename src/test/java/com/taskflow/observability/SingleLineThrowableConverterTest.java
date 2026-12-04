package com.taskflow.observability;

import static org.assertj.core.api.Assertions.assertThat;
import static org.junit.jupiter.api.Assertions.assertTimeoutPreemptively;

import ch.qos.logback.classic.Level;
import ch.qos.logback.classic.LoggerContext;
import ch.qos.logback.classic.PatternLayout;
import ch.qos.logback.classic.spi.LoggingEvent;
import java.time.Duration;
import java.util.Map;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.ValueSource;

class SingleLineThrowableConverterTest {

    private static final String SERVICE_FRAME = "com.taskflow.planning.task.TaskService";

    private final LoggerContext context = new LoggerContext();
    private PatternLayout layout;

    @BeforeEach
    void setUp() throws Exception {
        layout = SyslogLayouts.create(context);
    }

    @Test
    @DisplayName("예외 메시지의 줄바꿈과 | 는 치환되어 가짜 구분 조각을 만들지 못한다")
    void exceptionMessageCannotForgeSegments() {
        Throwable error = new IllegalStateException(
                "bad value x\n | at com.taskflow.config.SecurityConfig.foo(SecurityConfig.java:1)");
        error.setStackTrace(new StackTraceElement[] {frame(SERVICE_FRAME, "listTasks", "TaskService.java", 230)});

        String[] segments = segments(format("Unexpected error", error));

        assertThat(segments).hasSize(3);
        assertThat(segments[1])
                .startsWith(
                        "java.lang.IllegalStateException: bad value x  ¦ at com.taskflow.config.SecurityConfig.foo");
        assertThat(segments[2]).startsWith("at " + SERVICE_FRAME + ".listTasks");
    }

    @Test
    @DisplayName("로그 메시지의 줄바꿈과 | 도 치환된다")
    void logMessageCannotForgeSegments() {
        String line = format("Type mismatch: x\n | java.lang.FakeException: y | at com.taskflow.A.b(A.java:1)", null);

        assertThat(line).doesNotContain("\n", "\r");
        assertThat(segments(line)).hasSize(1);
        assertThat(line).contains("Type mismatch: x  ¦ java.lang.FakeException: y ¦ at com.taskflow.A.b(A.java:1)");
    }

    @Test
    @DisplayName("호출 기록은 맨 위 3줄과 com.taskflow 줄만 남긴다")
    void keepsTopThreeAndApplicationFrames() {
        StackTraceElement[] frames = new StackTraceElement[12];
        for (int i = 0; i < frames.length; i++) {
            frames[i] = frame("java.util.Lib" + i, "run", "Lib" + i + ".java", i + 1);
        }
        frames[10] = frame(SERVICE_FRAME, "listTasks", "TaskService.java", 230);
        Throwable error = new NullPointerException("null compare");
        error.setStackTrace(frames);

        String[] segments = segments(format("Unexpected error", error));

        assertThat(segments)
                .containsExactly(
                        "Unexpected error",
                        "java.lang.NullPointerException: null compare",
                        "at java.util.Lib0.run(Lib0.java:1)",
                        "at java.util.Lib1.run(Lib1.java:2)",
                        "at java.util.Lib2.run(Lib2.java:3)",
                        "at " + SERVICE_FRAME + ".listTasks(TaskService.java:230)");
    }

    @Test
    @DisplayName("우리 코드 줄이 없는 예외는 맨 위 3줄만 남긴다")
    void keepsOnlyTopThreeWithoutApplicationFrames() {
        StackTraceElement[] frames = new StackTraceElement[12];
        for (int i = 0; i < frames.length; i++) {
            frames[i] = frame("com.zaxxer.hikari.Pool" + i, "get", "Pool" + i + ".java", i + 1);
        }
        Throwable error = new IllegalStateException("Connection is not available");
        error.setStackTrace(frames);

        assertThat(segments(format("Servlet.service() failed", error))).hasSize(5);
    }

    @Test
    @DisplayName("래퍼 예외는 원인과 겹치는 프레임을 반복하지 않고 자기 프레임만 남긴다")
    void wrapperKeepsOnlyItsOwnFrames() {
        StackTraceElement lib = frame("java.util.Lib", "run", "Lib.java", 1);
        StackTraceElement service = frame(SERVICE_FRAME, "listTasks", "TaskService.java", 230);
        Throwable cause = new IllegalArgumentException("root cause");
        cause.setStackTrace(new StackTraceElement[] {lib, service});
        Throwable outer = new IllegalStateException("outer", cause);
        outer.setStackTrace(new StackTraceElement[] {
            frame("com.taskflow.planning.task.TaskController", "list", "TaskController.java", 40), lib, service
        });

        assertThat(segments(format("Unexpected error", outer)))
                .containsExactly(
                        "Unexpected error",
                        "java.lang.IllegalArgumentException: root cause",
                        "at java.util.Lib.run(Lib.java:1)",
                        "at " + SERVICE_FRAME + ".listTasks(TaskService.java:230)",
                        "Wrapped by: java.lang.IllegalStateException: outer",
                        "at com.taskflow.planning.task.TaskController.list(TaskController.java:40)");
    }

    @ParameterizedTest
    @ValueSource(strings = {"\n", "\r", "\r\n", "\t", "\u0000", "\u0085", "\u2028", "\u2029", "\u007f"})
    @DisplayName("모든 제어문자와 줄 구분 문자는 메시지와 예외 메시지에서 공백으로 바뀐다")
    void everyLineBreakCharacterIsFlattened(String lineBreak) {
        Throwable error = new IllegalStateException("a" + lineBreak + "b");

        String line = format("c" + lineBreak + "d", error);

        assertThat(line)
                .startsWith("backend: ERROR scheduling-1/c.t.Some : c d | java.lang.IllegalStateException: a b");
        assertThat(line).doesNotContain(lineBreak);
    }

    @Test
    @DisplayName("메시지가 없는 예외도 클래스 이름으로 한 줄이 남는다")
    void exceptionWithoutMessageKeepsItsClassName() {
        Throwable error = withoutFrames(new IllegalStateException());

        assertThat(segments(format("Unexpected error", error)))
                .containsExactly("Unexpected error", "java.lang.IllegalStateException");
    }

    @Test
    @DisplayName("긴 공백이 이어지는 메시지도 락을 오래 잡지 않고 처리한다")
    void longWhitespaceRunsAreCheap() {
        String spaces = " ".repeat(200_000);

        assertTimeoutPreemptively(Duration.ofSeconds(1), () -> {
            format("x" + spaces + "y", new IllegalStateException("m" + spaces + "n"));
        });
    }

    @Test
    @DisplayName("원인 사슬이 길어도 진짜 루트 원인이 먼저 나온다")
    void deepCauseChainStartsWithTheRealRoot() {
        Throwable error = withoutFrames(new IllegalStateException("root"));
        for (int depth = 0; depth < 30; depth++) {
            error = withoutFrames(new IllegalStateException("wrapper " + depth, error));
        }

        String[] segments = segments(format("Unexpected error", error));

        assertThat(segments[1]).isEqualTo("java.lang.IllegalStateException: root");
        assertThat(segments[segments.length - 1]).isEqualTo("Wrapped by: java.lang.IllegalStateException: wrapper 29");
    }

    private static Throwable withoutFrames(Throwable error) {
        error.setStackTrace(new StackTraceElement[0]);
        return error;
    }

    private static StackTraceElement frame(String className, String method, String file, int line) {
        return new StackTraceElement(className, method, file, line);
    }

    private static String[] segments(String line) {
        return line.substring("backend: ERROR scheduling-1/c.t.Some : ".length())
                .split(" \\| ");
    }

    private String format(String message, Throwable error) {
        LoggingEvent event =
                new LoggingEvent("c.t.Some", context.getLogger("c.t.Some"), Level.ERROR, message, error, null);
        event.setMDCPropertyMap(Map.of());
        event.setThreadName("scheduling-1");
        return layout.doLayout(event);
    }
}
