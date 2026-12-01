package com.taskflow.identity.auth;

import com.taskflow.common.ratelimit.RedisSlidingWindowLog;
import com.taskflow.observability.TaskFlowMetrics;
import java.net.InetAddress;
import java.net.UnknownHostException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.time.Duration;
import java.time.Instant;
import java.util.HexFormat;
import lombok.extern.slf4j.Slf4j;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.dao.DataAccessException;
import org.springframework.stereotype.Component;

@Slf4j
@Component
public class DemoIpLimiter {

    private static final Duration WINDOW = Duration.ofHours(24);
    private static final String KEY_PREFIX = "demo:ip:";

    private final RedisSlidingWindowLog window;
    private final TaskFlowMetrics metrics;
    private final int maxSessionsPerIp;

    public DemoIpLimiter(
            RedisSlidingWindowLog window,
            TaskFlowMetrics metrics,
            @Value("${taskflow.demo.max-sessions-per-ip:7}") int maxSessionsPerIp) {
        this.window = window;
        this.metrics = metrics;
        this.maxSessionsPerIp = maxSessionsPerIp;
    }

    public boolean tryAcquire(String ip, Instant now) {
        try {
            return window.tryAcquire(KEY_PREFIX + sha256(bucket(ip)), now, WINDOW, maxSessionsPerIp);
        } catch (DataAccessException e) {
            metrics.demoIpLimiterUnavailable();
            log.warn(
                    "Demo IP limiter unavailable, allowing request. errorType={}",
                    e.getClass().getSimpleName());
            return true;
        }
    }

    private static String bucket(String ip) {
        if (!ip.contains(":")) {
            return ip;
        }
        try {
            byte[] address = InetAddress.getByName(ip).getAddress();
            return address.length == 16 ? HexFormat.of().formatHex(address, 0, 8) + "/64" : ip;
        } catch (UnknownHostException e) {
            return ip;
        }
    }

    private static String sha256(String value) {
        try {
            byte[] digest = MessageDigest.getInstance("SHA-256").digest(value.getBytes(StandardCharsets.UTF_8));
            return HexFormat.of().formatHex(digest);
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException("SHA-256 unavailable", e);
        }
    }
}
