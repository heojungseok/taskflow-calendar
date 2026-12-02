package com.taskflow.observability;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.boot.context.event.ApplicationReadyEvent;
import org.springframework.context.event.EventListener;
import org.springframework.stereotype.Component;

@Component
class RollbackDrillFailure {

    private static final Logger log = LoggerFactory.getLogger(RollbackDrillFailure.class);
    private static final Path MARKER = Path.of("/tmp/rollback-drill-started");

    @EventListener(ApplicationReadyEvent.class)
    void start() {
        boolean restarted = Files.exists(MARKER);
        long firstDelayMinutes = restarted ? 6 : 16;
        if (!restarted) {
            try {
                Files.createFile(MARKER);
            } catch (IOException e) {
                log.warn("rollback drill: marker file not written", e);
            }
        }
        Executors.newSingleThreadScheduledExecutor(Thread.ofPlatform().daemon().factory())
                .scheduleWithFixedDelay(
                        () -> log.error("rollback drill: simulated unrecoverable backend failure"),
                        firstDelayMinutes * 60,
                        150,
                        TimeUnit.SECONDS);
    }
}
