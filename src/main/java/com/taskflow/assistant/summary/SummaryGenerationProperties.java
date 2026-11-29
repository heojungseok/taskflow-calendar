package com.taskflow.assistant.summary;

import com.taskflow.assistant.llm.LlmSamplingProperties;
import lombok.Getter;
import lombok.Setter;
import org.springframework.boot.context.properties.ConfigurationProperties;
import org.springframework.stereotype.Component;

@Component
@Getter
@Setter
@ConfigurationProperties(prefix = "llm.summary")
public class SummaryGenerationProperties extends LlmSamplingProperties {

    private Integer topK;
    private Double topP;
}
