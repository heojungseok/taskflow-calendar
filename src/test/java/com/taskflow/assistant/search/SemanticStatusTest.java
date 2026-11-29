package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.when;

import com.taskflow.observability.TaskFlowMetrics;
import io.micrometer.core.instrument.simple.SimpleMeterRegistry;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

/**
 * 상태 매핑이 이 변경의 핵심이다. 여기가 틀리면 조용한 실패가 그대로 돌아온다.
 */
class SemanticStatusTest {

    private TaskSearchEmbeddingService serviceWith(boolean enabled, boolean storeAvailable) {
        SearchProperties properties = new SearchProperties();
        properties.setSemanticEnabled(enabled);

        TaskSearchEmbeddingStore store = mock(TaskSearchEmbeddingStore.class);
        when(store.isAvailable()).thenReturn(storeAvailable);

        return new TaskSearchEmbeddingService(
                properties, store, null, null, new TaskFlowMetrics(new SimpleMeterRegistry()), null, null, null);
    }

    @Test
    @DisplayName("정상이면 READY")
    void readyWhenEverythingWorks() {
        assertThat(serviceWith(true, true).semanticStatus()).isEqualTo(SemanticSearchStatus.READY);
    }

    @Test
    @DisplayName("설정으로 껐으면 DISABLED")
    void disabledWhenTurnedOff() {
        assertThat(serviceWith(false, true).semanticStatus()).isEqualTo(SemanticSearchStatus.DISABLED);
    }

    @Test
    @DisplayName("스토어가 죽었으면 UNAVAILABLE - DISABLED로 뭉개면 화면에 안 뜬다")
    void unavailableWhenStoreIsDown() {
        assertThat(serviceWith(true, false).semanticStatus()).isEqualTo(SemanticSearchStatus.UNAVAILABLE);
    }
}
