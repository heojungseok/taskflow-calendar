package com.taskflow.observability;

import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.stereotype.Component;

@Component
class RollbackExperimentErrorLog {

    private static final Logger log = LoggerFactory.getLogger(RollbackExperimentErrorLog.class);

    @Scheduled(initialDelay = 1_020_000, fixedDelay = 300_000)
    void logError() {
        log.error("rollback experiment: simulated backend error");
    }
}
