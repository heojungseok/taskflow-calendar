package com.taskflow.observability;

import static org.assertj.core.api.Assertions.assertThat;

import ch.qos.logback.classic.LoggerContext;
import ch.qos.logback.classic.PatternLayout;
import ch.qos.logback.core.pattern.DynamicConverter;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** 운영 logback-spring.xml의 syslog 패턴과 변환기 등록을 그대로 읽어 만든 레이아웃. */
final class SyslogLayouts {

    private static final Path LOGBACK = Path.of("src/main/resources/logback-spring.xml");
    private static final Pattern SUFFIX = Pattern.compile("<suffixPattern>(.*)</suffixPattern>");
    private static final Pattern RULE =
            Pattern.compile("<conversionRule conversionWord=\"(\\w+)\" class=\"([\\w.]+)\"\\s*/>");

    private SyslogLayouts() {}

    static PatternLayout create(LoggerContext context) throws IOException {
        String logback = Files.readString(LOGBACK);
        Matcher suffix = SUFFIX.matcher(logback);
        assertThat(suffix.find()).isTrue();
        PatternLayout layout = new PatternLayout();
        layout.setContext(context);
        Matcher rule = RULE.matcher(logback);
        while (rule.find()) {
            String converterClass = rule.group(2);
            layout.getInstanceConverterMap().put(rule.group(1), () -> newConverter(converterClass));
        }
        layout.setPattern(suffix.group(1).replace("&lt;", "<").replace("&gt;", ">"));
        layout.start();
        return layout;
    }

    private static DynamicConverter newConverter(String className) {
        try {
            return (DynamicConverter)
                    Class.forName(className).getDeclaredConstructor().newInstance();
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }
}
