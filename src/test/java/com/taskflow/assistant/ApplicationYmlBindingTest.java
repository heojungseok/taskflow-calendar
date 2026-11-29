package com.taskflow.assistant;

import static org.assertj.core.api.Assertions.assertThat;

import java.io.IOException;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.boot.env.YamlPropertySourceLoader;
import org.springframework.core.env.MutablePropertySources;
import org.springframework.core.env.PropertySourcesPropertyResolver;
import org.springframework.core.io.ClassPathResource;

class ApplicationYmlBindingTest {

    @Test
    @DisplayName("환경 변수가 없으면 요약 샘플링 값, 검색 임베딩 차원, 임베딩 모델 기본값을 쓴다")
    void defaults() throws IOException {
        MutablePropertySources sources = new MutablePropertySources();
        new YamlPropertySourceLoader()
                .load("application", new ClassPathResource("application.yml"))
                .forEach(sources::addLast);
        PropertySourcesPropertyResolver resolver = new PropertySourcesPropertyResolver(sources);

        assertThat(resolver.getProperty("llm.summary.temperature")).isEqualTo("1.0");
        assertThat(resolver.getProperty("llm.summary.top-k")).isEqualTo("20");
        assertThat(resolver.getProperty("llm.summary.top-p")).isEqualTo("0.8");
        assertThat(resolver.getProperty("llm.search.embedding-dimensions")).isEqualTo("768");
        assertThat(resolver.getProperty("llm.ollama.embedding-model")).isEqualTo("embeddinggemma");
    }
}
