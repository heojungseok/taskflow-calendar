package com.taskflow.assistant.llm.bakeoff;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;

final class ConcurrencyProbe {

    private ConcurrencyProbe() {}

    static ConcurrencyResult run(Candidate candidate, FeatureRunner runner, int requests) throws Exception {
        ExecutorService pool = Executors.newFixedThreadPool(requests);
        CountDownLatch start = new CountDownLatch(1);
        try {
            List<Future<CallResult>> futures = new ArrayList<>();
            for (int i = 0; i < requests; i++) {
                int caseIndex = i % runner.caseIds().size();
                futures.add(pool.submit(() -> {
                    start.await();
                    return CallExecutor.execute(candidate, runner, caseIndex, 0, false);
                }));
            }
            long startedAt = System.nanoTime();
            start.countDown();
            List<Long> latencies = new ArrayList<>();
            List<String> errors = new ArrayList<>();
            int successes = 0;
            for (Future<CallResult> future : futures) {
                CallResult result = future.get();
                latencies.add(result.latencyMs());
                if (result.ok()) {
                    successes++;
                } else {
                    errors.add(result.errorCode());
                }
            }
            return new ConcurrencyResult(
                    candidate.id(),
                    runner.feature(),
                    requests,
                    successes,
                    CallExecutor.elapsedMs(startedAt),
                    latencies,
                    errors);
        } finally {
            pool.shutdownNow();
        }
    }
}
