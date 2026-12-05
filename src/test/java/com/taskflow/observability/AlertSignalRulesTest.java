package com.taskflow.observability;

import static org.assertj.core.api.Assertions.assertThat;

import ch.qos.logback.classic.Level;
import ch.qos.logback.classic.LoggerContext;
import ch.qos.logback.classic.spi.LoggingEvent;
import com.taskflow.identity.web.GoogleOAuthController;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Nested;
import org.junit.jupiter.api.Test;

class AlertSignalRulesTest {

    private static final Path ALERTS = Path.of("deploy/grafana/provisioning/alerting/taskflow.yml");
    private static final Path SECURITY = Path.of("deploy/grafana/provisioning/alerting/security.yml");
    private static final List<String> LLM_URIS = List.of(
            "/api/search/tasks",
            "/api/projects/{projectId}/weekly-summary",
            "/api/projects/{projectId}/task-recommendations");

    @Nested
    @DisplayName("WARN 급증 알림")
    class WarnSurge {

        @Test
        @DisplayName("요청·스케줄 스레드의 WARN은 세고 기동 경고와 JDBC 오류 WARN은 세지 않는다")
        void countsRuntimeWarningsOnly() throws Exception {
            String rule = rule(ALERTS, "taskflow-backend-warn-surge");
            Pattern include = Pattern.compile(group(rule, "\\|~ `([^`]+)`"));
            Pattern exclude = Pattern.compile(group(rule, "!~ `([^`]+)`"));

            List<String> counted = List.of(
                    line(Level.WARN, "com.taskflow.assistant.LlmClient", "http-nio-8080-exec-3", "timed out"),
                    line(Level.WARN, "com.taskflow.calendarsync.CalendarOutboxWorker", "scheduling-1", "retry"));
            List<String> ignored = List.of(
                    line(Level.WARN, "com.taskflow.Some", "main", "startup"),
                    line(Level.WARN, "org.hibernate.orm.deprecation", "main", "HHH90000025"),
                    line(
                            Level.WARN,
                            "com.taskflow.common.GlobalExceptionHandler",
                            "http-nio-8080-exec-4",
                            "Resource not found"),
                    line(Level.WARN, "com.taskflow.identity.auth.DemoIpLimiter", "http-nio-8080-exec-5", "limit"),
                    line(
                            Level.WARN,
                            "org.springframework.boot.jpa.autoconfigure.JpaBaseConfiguration$JpaWebConfiguration",
                            "main",
                            "spring.jpa.open-in-view is enabled by default"),
                    line(Level.WARN, "org.hibernate.orm.jdbc.error", "http-nio-8080-exec-1", "pool"),
                    line(Level.ERROR, "com.taskflow.Some", "http-nio-8080-exec-1", "failed"));
            for (String line : counted) {
                assertThat(include.matcher(line).find()
                                && !exclude.matcher(line).find())
                        .as(line)
                        .isTrue();
            }
            for (String line : ignored) {
                assertThat(include.matcher(line).find()
                                && !exclude.matcher(line).find())
                        .as(line)
                        .isFalse();
            }
        }

        @Test
        @DisplayName("10분에 5건부터 울리고 backend 알림이라 분석기로도 가며 로그가 없으면 정상이다")
        void firesFromFiveInTenMinutes() throws Exception {
            assertThat(rule(ALERTS, "taskflow-backend-warn-surge"))
                    .contains("[10m]", "type: gt, params: [4]", "service: backend", "noDataState: OK")
                    .contains("summary: Backend WARN 급증", "__panelId__: \"50\"");
        }
    }

    @Nested
    @DisplayName("증상 알림")
    class Symptoms {

        @Test
        @DisplayName("5xx는 nginx 접근 로그로 10분에 3건부터 울려 backend가 죽은 502도 센다")
        void serverErrorsFromThreeInTenMinutes() throws Exception {
            assertThat(rule(ALERTS, "taskflow-backend-5xx"))
                    .contains("{service=\"nginx\"} | json | __error__=\"\" | status >= 500 [10m]")
                    .contains("type: gt, params: [2]", "service: backend", "__panelId__: \"4\"")
                    .contains("summary: Backend 5xx 응답");
        }

        @Test
        @DisplayName("p95는 LLM 세 경로를 빼고 10분 요청이 5건 이상일 때 2초를 넘으면 울린다")
        void latencyExcludesLlmAndNeedsTraffic() throws Exception {
            String rule = rule(ALERTS, "taskflow-backend-latency");
            Pattern llm = Pattern.compile("^(?:" + group(rule, "uri!~\"([^\"]+)\"") + ")$");

            assertThat(LLM_URIS).allMatch(uri -> llm.matcher(uri).matches());
            assertThat(llm.matcher("/api/projects/{projectId}/tasks").matches()).isFalse();
            assertThat(llm.matcher("UNKNOWN").matches()).as("스캐너 404").isTrue();
            assertThat(rule)
                    .contains("histogram_quantile(0.95", "[10m]", ">= 5")
                    .contains("type: gt, params: [2]", "service: backend", "__panelId__: \"3\"")
                    .contains("summary: Backend 응답 지연");
        }
    }

    @Nested
    @DisplayName("스레드 접두어가 붙은 실제 줄")
    class ThreadPrefixedLines {

        @Test
        @DisplayName("로그 끊김 알림 정규식이 스케줄 스레드의 heartbeat 줄에 맞는다")
        void heartbeatRegexMatchesSchedulerLine() throws Exception {
            Pattern heartbeat = Pattern.compile(group(rule(ALERTS, "taskflow-log-pipeline-silent"), "\\|~ `([^`]+)`"));

            String line = line(
                    Level.INFO, LogPipelineHeartbeat.class.getName(), "scheduling-1", LogPipelineHeartbeat.MESSAGE);

            assertThat(line).startsWith("INFO  scheduling-1/");
            assertThat(heartbeat.matcher(line).find()).as(line).isTrue();
        }

        @Test
        @DisplayName("OAuth 실패 알림의 두 정규식이 요청 스레드의 실패 줄에 맞는다")
        void oauthRegexesMatchRequestLines() throws Exception {
            String rule = rule(SECURITY, "taskflow-sec-oauth-failures");
            Matcher regexes = Pattern.compile("\\|~ `([^`]+)`").matcher(rule);
            String logger = GoogleOAuthController.class.getName();

            assertThat(regexes.find()).isTrue();
            assertThat(Pattern.compile(regexes.group(1))
                            .matcher(line(
                                    Level.WARN,
                                    logger,
                                    "http-nio-8080-exec-2",
                                    "OAuth callback failed. reason=server_error"))
                            .find())
                    .isTrue();
            assertThat(regexes.find()).isTrue();
            assertThat(Pattern.compile(regexes.group(1))
                            .matcher(line(
                                    Level.WARN,
                                    logger,
                                    "http-nio-8080-exec-2",
                                    "OAuth callback failed. reason=state_invalid"))
                            .find())
                    .isTrue();
        }
    }

    private static String line(Level level, String logger, String thread, String message) throws Exception {
        LoggerContext context = new LoggerContext();
        LoggingEvent event = new LoggingEvent(logger, context.getLogger(logger), level, message, null, null);
        event.setThreadName(thread);
        event.setMDCPropertyMap(Map.of());
        return SyslogLayouts.create(context).doLayout(event).substring("backend: ".length());
    }

    private static String rule(Path file, String uid) throws Exception {
        String alerts = Files.readString(file);
        int start = alerts.indexOf("uid: " + uid);
        assertThat(start).as(uid).isNotNegative();
        int next = alerts.indexOf("\n      - uid: ", start);
        return next < 0 ? alerts.substring(start) : alerts.substring(start, next);
    }

    private static String group(String text, String regex) {
        Matcher matcher = Pattern.compile(regex).matcher(text);
        assertThat(matcher.find()).as(regex).isTrue();
        return matcher.group(1);
    }
}
