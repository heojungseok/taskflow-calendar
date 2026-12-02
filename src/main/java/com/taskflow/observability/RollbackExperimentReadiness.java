package com.taskflow.observability;

import org.springframework.boot.availability.AvailabilityChangeEvent;
import org.springframework.boot.availability.ReadinessState;
import org.springframework.context.ApplicationContext;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.stereotype.Component;

@Component
class RollbackExperimentReadiness {

    private final ApplicationContext context;

    RollbackExperimentReadiness(ApplicationContext context) {
        this.context = context;
    }

    @Scheduled(initialDelay = 90_000, fixedDelay = Long.MAX_VALUE)
    void refuseTraffic() {
        AvailabilityChangeEvent.publish(context, ReadinessState.REFUSING_TRAFFIC);
    }
}
