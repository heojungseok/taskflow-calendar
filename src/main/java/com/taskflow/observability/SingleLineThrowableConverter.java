package com.taskflow.observability;

import ch.qos.logback.classic.pattern.ThrowableProxyConverter;
import ch.qos.logback.classic.spi.IThrowableProxy;
import ch.qos.logback.classic.spi.StackTraceElementProxy;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Pattern;

public class SingleLineThrowableConverter extends ThrowableProxyConverter {

    private static final String SEPARATOR = " | ";
    private static final String APPLICATION_PACKAGE = "com.taskflow.";
    private static final int LEADING_FRAMES = 3;
    private static final Pattern LINE_BREAKS = Pattern.compile("[\\p{Cntrl}\\u2028\\u2029\\u0085]+");

    @Override
    protected String throwableProxyToString(IThrowableProxy proxy) {
        List<IThrowableProxy> chain = new ArrayList<>();
        for (IThrowableProxy current = proxy; current != null && !current.isCyclic(); current = current.getCause()) {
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
