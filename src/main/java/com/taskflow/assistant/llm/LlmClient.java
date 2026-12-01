package com.taskflow.assistant.llm;

import java.util.List;
import java.util.Map;
import java.util.function.Function;
import java.util.stream.Collectors;
import org.springframework.stereotype.Component;

@Component
public class LlmClient {

    private final Map<String, LlmProvider> providers;
    private final LlmRoutingProperties routing;
    private final LlmCallGate gate;

    public LlmClient(List<LlmProvider> providers, LlmRoutingProperties routing, LlmCallGate gate) {
        this.providers = providers.stream().collect(Collectors.toMap(LlmProvider::name, Function.identity()));
        this.routing = routing;
        this.gate = gate;
        for (LlmFeature feature : LlmFeature.values()) {
            String name = routing.providerFor(feature);
            if (!this.providers.containsKey(name)) {
                throw new IllegalStateException("Unknown LLM provider: " + name);
            }
        }
    }

    public LlmResponse generate(LlmRequest request) {
        return gate.call(request.feature(), () -> providerFor(request.feature()).generate(request));
    }

    public String modelId(LlmFeature feature) {
        LlmProvider provider = providerFor(feature);
        return provider.name() + ":" + provider.model(feature);
    }

    public String providerName(LlmFeature feature) {
        return providerFor(feature).name();
    }

    private LlmProvider providerFor(LlmFeature feature) {
        return providers.get(routing.providerFor(feature));
    }
}
