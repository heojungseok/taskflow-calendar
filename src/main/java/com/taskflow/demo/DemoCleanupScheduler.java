package com.taskflow.demo;

import com.taskflow.identity.user.Provider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.observability.TaskFlowMetrics;
import java.time.Duration;
import java.time.Instant;
import java.util.List;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty;
import org.springframework.data.domain.Limit;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.stereotype.Component;

@Slf4j
@Component
@ConditionalOnProperty(prefix = "taskflow.demo.cleanup", name = "enabled", havingValue = "true", matchIfMissing = true)
@RequiredArgsConstructor
public class DemoCleanupScheduler {

    private final UserRepository userRepository;
    private final DemoCleanupService cleanupService;
    private final TaskFlowMetrics metrics;

    private static final int BATCH_SIZE = 100;
    private static final int MAX_BATCHES_PER_RUN = 20;

    @Scheduled(fixedDelay = 300_000, initialDelay = 300_000)
    public void cleanupExpiredUsers() {
        Instant now = Instant.now();
        Instant expiredBefore = now.minusSeconds(60);
        for (int batch = 0; batch < MAX_BATCHES_PER_RUN; batch++) {
            List<User> expired = userRepository.findByProviderAndExpiresAtLessThanEqualOrderByExpiresAtAsc(
                    Provider.DEMO, expiredBefore, Limit.of(BATCH_SIZE));
            if (batch == 0) {
                recordOldestExpiredAge(expired, now);
            }
            boolean allCleaned = cleanupBatch(expired, expiredBefore);
            if (expired.size() < BATCH_SIZE || !allCleaned) {
                return;
            }
        }
    }

    private void recordOldestExpiredAge(List<User> expired, Instant now) {
        Instant oldest = expired.isEmpty() ? null : expired.get(0).getExpiresAt();
        metrics.setOldestExpiredAgeSeconds(
                oldest == null ? 0 : Duration.between(oldest, now).toSeconds());
    }

    private boolean cleanupBatch(List<User> expired, Instant expiredBefore) {
        boolean allCleaned = true;
        for (User user : expired) {
            try {
                if (cleanupService.cleanup(user.getId(), expiredBefore)) {
                    metrics.demoUserExpired();
                } else {
                    allCleaned = false;
                }
            } catch (RuntimeException e) {
                allCleaned = false;
                metrics.demoCleanupFailed();
                log.error("Demo cleanup failed. errorType={}", e.getClass().getSimpleName());
            }
        }
        return allCleaned;
    }
}
