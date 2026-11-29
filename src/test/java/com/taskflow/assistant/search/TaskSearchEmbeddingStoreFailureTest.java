package com.taskflow.assistant.search;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyString;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.when;

import java.sql.SQLException;
import java.util.Collections;
import java.util.List;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.dao.DataIntegrityViolationException;
import org.springframework.dao.QueryTimeoutException;
import org.springframework.jdbc.CannotGetJdbcConnectionException;
import org.springframework.jdbc.core.JdbcTemplate;

class TaskSearchEmbeddingStoreFailureTest {

    private final JdbcTemplate jdbcTemplate = mock(JdbcTemplate.class);
    private final GeminiSearchProperties properties = new GeminiSearchProperties();
    private TaskSearchEmbeddingStore store;
    private List<Double> vector;

    @BeforeEach
    void setUp() {
        store = new TaskSearchEmbeddingStore(jdbcTemplate, properties);
        vector = Collections.nCopies(properties.getEmbeddingDimensions(), 0.01d);
    }

    @Test
    @DisplayName("커넥션을 얻지 못하는 일시 오류는 저장과 삭제 뒤에도 의미 검색을 끄지 않는다")
    void connectionFailureKeepsStoreAvailable() {
        when(jdbcTemplate.update(anyString(), any(Object[].class)))
                .thenThrow(new CannotGetJdbcConnectionException("pool exhausted"));

        store.upsert(1L, "text", "hash", vector);
        store.delete(1L);

        assertThat(store.isAvailable()).isTrue();
    }

    @Test
    @DisplayName("일시적 데이터 접근 오류도 의미 검색을 끄지 않는다")
    void transientFailureKeepsStoreAvailable() {
        when(jdbcTemplate.update(anyString(), any(Object[].class))).thenThrow(new QueryTimeoutException("timeout"));

        store.upsert(1L, "text", "hash", vector);
        store.delete(1L);

        assertThat(store.isAvailable()).isTrue();
    }

    @Test
    @DisplayName("외래 키 위반이 아닌 무결성 오류는 의미 검색을 끈다")
    void nonForeignKeyIntegrityViolationDisablesStore() {
        when(jdbcTemplate.update(anyString(), any(Object[].class)))
                .thenThrow(new DataIntegrityViolationException("bad", new SQLException("not null", "23502")));

        store.upsert(1L, "text", "hash", vector);

        assertThat(store.isAvailable()).isFalse();
    }
}
