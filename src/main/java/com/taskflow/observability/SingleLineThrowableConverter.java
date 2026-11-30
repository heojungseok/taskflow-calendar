package com.taskflow.observability;

import ch.qos.logback.classic.pattern.ThrowableProxyConverter;
import ch.qos.logback.classic.spi.IThrowableProxy;
import ch.qos.logback.classic.spi.StackTraceElementProxy;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Pattern;

/**
 * syslog 한 줄에 실을 예외 조각을 루트 원인부터 ` | `로 이어 붙여 만든다.
 *
 * <p>예외 메시지에는 방문자 입력이 반영될 수 있으므로 줄바꿈과 {@code |}를 치환해, 구분자 ` | `는 이 클래스만 만들 수 있게 한다.
 * 호출 기록은 원인을 알려 주는 맨 위 줄과 우리 코드 줄만 남겨 길이 한도 안에 우리 코드가 들어오게 한다.
 */
public class SingleLineThrowableConverter extends ThrowableProxyConverter {

    private static final String SEPARATOR = " | ";
    private static final String APPLICATION_PACKAGE = "com.taskflow.";
    private static final int LEADING_FRAMES = 3;
    private static final int MAX_CHAIN = 20;
    private static final Pattern LINE_BREAKS = Pattern.compile("\\s*[\\p{Cntrl}\\u2028\\u2029\\u0085]+\\s*");

    @Override
    protected String throwableProxyToString(IThrowableProxy proxy) {
        List<IThrowableProxy> chain = new ArrayList<>();
        for (IThrowableProxy current = proxy;
                current != null && chain.size() < MAX_CHAIN;
                current = current.getCause()) {
            chain.add(current);
        }
        List<String> parts = new ArrayList<>();
        for (int i = chain.size() - 1; i >= 0; i--) {
            IThrowableProxy throwable = chain.get(i);
            boolean isRoot = i == chain.size() - 1;
            parts.add((isRoot ? "" : "Wrapped by: ") + describe(throwable));
            int shared = isRoot ? 0 : chain.get(i + 1).getCommonFrames();
            addFrames(parts, throwable, shared);
        }
        return String.join(SEPARATOR, parts);
    }

    private static String describe(IThrowableProxy throwable) {
        String message = throwable.getMessage();
        return message == null ? throwable.getClassName() : throwable.getClassName() + ": " + clean(message);
    }

    private static String clean(String message) {
        return LINE_BREAKS.matcher(message.replace('|', '¦')).replaceAll(" ");
    }

    private static void addFrames(List<String> parts, IThrowableProxy throwable, int shared) {
        StackTraceElementProxy[] frames = throwable.getStackTraceElementProxyArray();
        int count = Math.max(frames.length - shared, 0);
        for (int i = 0; i < count; i++) {
            StackTraceElement frame = frames[i].getStackTraceElement();
            if (i < LEADING_FRAMES || frame.getClassName().startsWith(APPLICATION_PACKAGE)) {
                parts.add("at " + frame);
            }
        }
    }
}
