package com.taskflow.assistant.recommendation;

import com.taskflow.assistant.llm.LlmSamplingProperties;
import org.springframework.boot.context.properties.ConfigurationProperties;
import org.springframework.stereotype.Component;

@Component
@ConfigurationProperties(prefix = "llm.recommendation")
public class RecommendationGenerationProperties extends LlmSamplingProperties {}
