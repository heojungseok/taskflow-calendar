package com.taskflow.assistant.llm;

import com.taskflow.observability.TaskFlowMetrics;
import java.time.Instant;
import java.util.List;
import lombok.extern.slf4j.Slf4j;
import org.springframework.dao.DataAccessException;
import org.springframework.data.redis.core.StringRedisTemplate;
import org.springframework.data.redis.core.script.RedisScript;
import org.springframework.stereotype.Component;

@Slf4j
@Component
public class LlmUserQuota {

    private static final String KEY_PREFIX = "llm:quota:";
    private static final long MILLIS_PER_MINUTE = 60_000L;
    private static final RedisScript<Long> CONSUME = RedisScript.of("""
            local capacity = tonumber(ARGV[1])
            local perMinute = tonumber(ARGV[2])
            local cost = tonumber(ARGV[3])
            local now = tonumber(ARGV[4])
            local ttl = tonumber(ARGV[5])
            local state = redis.call('HMGET', KEYS[1], 'tokens', 'ts')
            local tokens = tonumber(state[1])
            local ts = tonumber(state[2])
            if tokens == nil or ts == nil then
              tokens = capacity
              ts = now
            end
            local elapsed = math.max(0, now - ts)
            tokens = math.min(capacity, tokens + elapsed * perMinute / 60000)
            if tokens < cost then
              return 0
            end
            redis.call('HSET', KEYS[1], 'tokens', string.format('%.17g', tokens - cost), 'ts', string.format('%d', math.max(ts, now)))
            redis.call('PEXPIRE', KEYS[1], ttl)
            return 1
            """, Long.class);

    private final StringRedisTemplate redis;
    private final TaskFlowMetrics metrics;
    private final LlmLimitProperties properties;

    public LlmUserQuota(StringRedisTemplate redis, TaskFlowMetrics metrics, LlmLimitProperties properties) {
        this.redis = redis;
        this.metrics = metrics;
        this.properties = properties;
    }

    public boolean tryConsume(long userId, LlmTier tier, int cost, Instant now) {
        try {
            Long granted = redis.execute(
                    CONSUME,
                    List.of(KEY_PREFIX + userId),
                    String.valueOf(properties.bucketCapacityOf(tier)),
                    String.valueOf(properties.refillPerMinuteOf(tier)),
                    String.valueOf(cost),
                    String.valueOf(now.toEpochMilli()),
                    String.valueOf(fullRefillMillis(tier)));
            return granted != null && granted == 1L;
        } catch (DataAccessException e) {
            metrics.rateLimiterUnavailable("llm_user_quota");
            log.warn(
                    "LLM user quota unavailable, allowing request. errorType={}",
                    e.getClass().getSimpleName());
            return true;
        }
    }

    private long fullRefillMillis(LlmTier tier) {
        double minutes = properties.bucketCapacityOf(tier) / properties.refillPerMinuteOf(tier);
        return (long) Math.ceil(minutes * MILLIS_PER_MINUTE);
    }
}
