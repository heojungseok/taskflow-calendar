package com.taskflow.common.ratelimit;

import java.time.Duration;
import java.time.Instant;
import java.util.List;
import java.util.UUID;
import lombok.RequiredArgsConstructor;
import org.springframework.data.redis.core.StringRedisTemplate;
import org.springframework.data.redis.core.script.RedisScript;
import org.springframework.stereotype.Component;

@Component
@RequiredArgsConstructor
public class RedisSlidingWindowLog {

    private static final RedisScript<Long> ACQUIRE = RedisScript.of("""
            redis.call('ZREMRANGEBYSCORE', KEYS[1], '-inf', tonumber(ARGV[1]) - tonumber(ARGV[2]))
            if redis.call('ZCARD', KEYS[1]) >= tonumber(ARGV[3]) then
              return 0
            end
            redis.call('ZADD', KEYS[1], ARGV[1], ARGV[4])
            redis.call('PEXPIRE', KEYS[1], ARGV[2])
            return 1
            """, Long.class);

    private final StringRedisTemplate redis;

    public boolean tryAcquire(String key, Instant now, Duration window, int max) {
        Long acquired = redis.execute(
                ACQUIRE,
                List.of(key),
                String.valueOf(now.toEpochMilli()),
                String.valueOf(window.toMillis()),
                String.valueOf(max),
                UUID.randomUUID().toString());
        return acquired != null && acquired == 1L;
    }
}
