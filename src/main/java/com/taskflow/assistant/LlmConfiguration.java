package com.taskflow.assistant;

import com.taskflow.assistant.llm.LlmLimitProperties;
import com.taskflow.assistant.llm.LlmRoutingProperties;
import com.taskflow.assistant.llm.OllamaClients;
import com.taskflow.assistant.llm.OllamaLlmProperties;
import com.taskflow.assistant.llm.OllamaLlmProvider;
import org.springframework.ai.embedding.EmbeddingModel;
import org.springframework.boot.context.properties.EnableConfigurationProperties;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import tools.jackson.databind.ObjectMapper;

@Configuration
@EnableConfigurationProperties({LlmRoutingProperties.class, LlmLimitProperties.class, OllamaLlmProperties.class})
class LlmConfiguration {

    @Bean
    EmbeddingModel searchEmbeddingModel(OllamaLlmProperties properties) {
        return OllamaClients.searchEmbeddingModel(properties);
    }

    @Bean
    OllamaLlmProvider ollamaLlmProvider(OllamaLlmProperties properties, ObjectMapper objectMapper) {
        return new OllamaLlmProvider(properties, objectMapper);
    }
}
