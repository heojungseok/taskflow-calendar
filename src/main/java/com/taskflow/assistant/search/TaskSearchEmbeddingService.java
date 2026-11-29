package com.taskflow.assistant.search;

import com.taskflow.assistant.llm.LlmCallException;
import com.taskflow.assistant.llm.OllamaErrors;
import com.taskflow.assistant.llm.QueryEmbeddingOptions;
import com.taskflow.assistant.search.exception.TaskSearchGenerationException;
import com.taskflow.common.ErrorCode;
import com.taskflow.identity.user.Provider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.observability.TaskFlowMetrics;
import com.taskflow.planning.task.Task;
import com.taskflow.planning.task.TaskRepository;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.*;
import java.util.stream.Collectors;
import lombok.RequiredArgsConstructor;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.ai.embedding.Embedding;
import org.springframework.ai.embedding.EmbeddingModel;
import org.springframework.ai.embedding.EmbeddingOptions;
import org.springframework.ai.embedding.EmbeddingRequest;
import org.springframework.ai.embedding.EmbeddingResponse;
import org.springframework.context.ApplicationEventPublisher;
import org.springframework.stereotype.Service;
import org.springframework.transaction.support.TransactionTemplate;

@Service
@RequiredArgsConstructor
public class TaskSearchEmbeddingService {

    private static final Logger log = LoggerFactory.getLogger(TaskSearchEmbeddingService.class);

    static final String QUERY_PREFIX = "task: search result | query: ";
    static final String DOCUMENT_PREFIX = "title: none | text: ";

    private final SearchProperties properties;
    private final TaskSearchEmbeddingStore embeddingStore;
    private final TaskRepository taskRepository;
    private final UserRepository userRepository;
    private final TaskFlowMetrics metrics;
    private final EmbeddingModel embeddingModel;
    private final TransactionTemplate transactionTemplate;
    private final ApplicationEventPublisher eventPublisher;

    /**
     * 의미 검색이 왜 안 도는지까지 알려준다.
     * boolean 하나로 합치면 "꺼둔 것"과 "고장난 것"이 구분되지 않는다.
     */
    public SemanticSearchStatus semanticStatus() {
        if (!properties.isSemanticEnabled()) {
            return SemanticSearchStatus.DISABLED;
        }
        return embeddingStore.isAvailable() ? SemanticSearchStatus.READY : SemanticSearchStatus.UNAVAILABLE;
    }

    public boolean isSemanticEnabled() {
        return semanticStatus() == SemanticSearchStatus.READY;
    }

    public void requestRefreshOfStale(List<Task> tasks) {
        if (!isSemanticEnabled() || tasks.isEmpty() || isDemoOwned(tasks.get(0))) {
            return;
        }

        Map<Long, String> hashes = embeddingStore.findHashesByTaskIds(
                tasks.stream().map(Task::getId).collect(Collectors.toList()));

        List<Long> staleTaskIds = tasks.stream()
                .map(this::toDocument)
                .filter(document -> !document.textHash.equals(hashes.get(document.taskId)))
                .map(document -> document.taskId)
                .collect(Collectors.toList());

        if (!staleTaskIds.isEmpty()) {
            eventPublisher.publishEvent(new TaskEmbeddingRefreshRequested(staleTaskIds));
        }
    }

    private void embedAndStore(List<TaskDocument> staleDocuments) {
        int batchSize = Math.max(1, properties.getEmbeddingBatchSize());
        for (int i = 0; i < staleDocuments.size(); i += batchSize) {
            List<TaskDocument> batch = staleDocuments.subList(i, Math.min(i + batchSize, staleDocuments.size()));
            List<List<Double>> vectors = embedDocuments(batch.stream()
                    .map(document -> DOCUMENT_PREFIX + document.sourceText)
                    .collect(Collectors.toList()));
            for (int index = 0; index < batch.size() && index < vectors.size(); index++) {
                TaskDocument document = batch.get(index);
                embeddingStore.upsert(document.taskId, document.sourceText, document.textHash, vectors.get(index));
            }
        }
        log.info("Task search embeddings refreshed. refreshedCount={}", staleDocuments.size());
    }

    private Set<Long> demoOwnerIds(List<Task> tasks) {
        Set<Long> ownerIds =
                tasks.stream().map(task -> task.getProject().getOwnerUserId()).collect(Collectors.toSet());
        return userRepository.findAllById(ownerIds).stream()
                .filter(user -> user.getProvider() == Provider.DEMO)
                .map(User::getId)
                .collect(Collectors.toSet());
    }

    private boolean isDemoOwned(Task task) {
        return userRepository
                .findById(task.getProject().getOwnerUserId())
                .map(user -> user.getProvider() == Provider.DEMO)
                .orElse(false);
    }

    public void refreshTasks(List<Long> taskIds) {
        if (taskIds.isEmpty() || !isSemanticEnabled()) {
            return;
        }

        RefreshPlan plan = transactionTemplate.execute(status -> planRefresh(taskIds));
        plan.deletedTaskIds.forEach(embeddingStore::delete);
        if (!plan.staleDocuments.isEmpty()) {
            embedAndStore(plan.staleDocuments);
        }
    }

    private RefreshPlan planRefresh(List<Long> taskIds) {
        List<Task> tasks = taskRepository.findAllByIdInAndDeletedFalse(taskIds);
        Set<Long> liveTaskIds = tasks.stream().map(Task::getId).collect(Collectors.toSet());
        List<Long> deletedTaskIds =
                taskIds.stream().filter(id -> !liveTaskIds.contains(id)).collect(Collectors.toList());
        Set<Long> demoOwnerIds = demoOwnerIds(tasks);
        List<TaskDocument> documents = tasks.stream()
                .filter(task -> !demoOwnerIds.contains(task.getProject().getOwnerUserId()))
                .map(this::toDocument)
                .collect(Collectors.toList());
        Map<Long, String> hashes = embeddingStore.findHashesByTaskIds(
                documents.stream().map(document -> document.taskId).collect(Collectors.toList()));
        List<TaskDocument> stale = documents.stream()
                .filter(document -> !document.textHash.equals(hashes.get(document.taskId)))
                .collect(Collectors.toList());
        return new RefreshPlan(deletedTaskIds, stale);
    }

    public void deleteTask(Long taskId) {
        embeddingStore.delete(taskId);
    }

    public SemanticQuery embedQuery(String rawQuery) {
        SemanticSearchStatus status = semanticStatus();
        if (status != SemanticSearchStatus.READY) {
            return new SemanticQuery(List.of(), status);
        }
        List<List<Double>> vectors = embed(List.of(QUERY_PREFIX + rawQuery), new QueryEmbeddingOptions());
        if (vectors.isEmpty()) {
            return new SemanticQuery(List.of(), SemanticSearchStatus.UNAVAILABLE);
        }
        return new SemanticQuery(vectors.get(0), status);
    }

    /**
     * 유사도와 함께 "의미 검색이 실제로 탔는지"를 돌려준다.
     *
     * <p>상태를 나중에 따로 물으면 안 된다. 임베딩 호출이 실패하는 경로는
     * 스토어를 건드리지 않아 {@code available}이 true로 남고, 그러면
     * Ollama가 죽어 어휘 검색만 도는 상태가 READY로 보고된다.
     * 실패를 아는 지점이 값을 만드는 지점이어야 한다.
     */
    public SemanticSearchResult searchSimilarities(SemanticQuery query, Long ownerUserId) {
        if (query.vector().isEmpty()) {
            return new SemanticSearchResult(Map.of(), query.status());
        }

        Map<Long, Double> similarities =
                embeddingStore.searchSimilar(query.vector(), properties.getSemanticCandidateLimit(), ownerUserId);
        // 쿼리 도중 스토어가 죽었을 수 있으므로 여기서 다시 읽는다.
        return new SemanticSearchResult(similarities, semanticStatus());
    }

    private List<List<Double>> embedDocuments(List<String> documents) {
        return embed(documents, null);
    }

    private List<List<Double>> embed(List<String> documents, EmbeddingOptions options) {
        if (documents.isEmpty()) {
            return List.of();
        }

        try {
            return metrics.observeLlmCall("embedding", "ollama", () -> requestEmbeddings(documents, options));
        } catch (TaskSearchGenerationException e) {
            log.warn(
                    "Task search embedding request failed. errorCode={}",
                    e.getErrorCode().getCode());
            return List.of();
        }
    }

    private List<List<Double>> requestEmbeddings(List<String> documents, EmbeddingOptions options) {
        long startedAt = System.currentTimeMillis();
        EmbeddingResponse response;
        try {
            response = embeddingModel.call(new EmbeddingRequest(documents, options));
        } catch (RuntimeException e) {
            LlmCallException classified = OllamaErrors.classify(e, System.currentTimeMillis() - startedAt);
            throw new TaskSearchGenerationException(
                    classified.getErrorCode(), "LLM embedding request failed: " + classified.getMessage());
        }
        return toVectors(response, documents.size());
    }

    List<List<Double>> toVectors(EmbeddingResponse response, int expectedCount) {
        List<Embedding> embeddings = response.getResults();
        if (embeddings.size() != expectedCount) {
            throw invalidEmbeddingResponse();
        }

        List<List<Double>> vectors = new ArrayList<>(embeddings.size());
        for (Embedding embedding : embeddings) {
            float[] values = embedding.getOutput();
            if (values.length != properties.getEmbeddingDimensions()) {
                throw invalidEmbeddingResponse();
            }
            List<Double> vector = new ArrayList<>(values.length);
            for (float value : values) {
                vector.add((double) value);
            }
            vectors.add(vector);
        }
        return vectors;
    }

    private TaskSearchGenerationException invalidEmbeddingResponse() {
        return new TaskSearchGenerationException(
                ErrorCode.LLM_INVALID_RESPONSE, "LLM embedding response was incomplete");
    }

    private TaskDocument toDocument(Task task) {
        String sourceText = normalize(task.getProject().getName())
                + "\n"
                + normalize(task.getTitle())
                + "\n"
                + normalize(task.getDescription());
        return new TaskDocument(task.getId(), sourceText, sha256(sourceText));
    }

    private String normalize(String value) {
        if (value == null || value.isBlank()) {
            return "";
        }
        return value.trim();
    }

    private String sha256(String value) {
        try {
            MessageDigest digest = MessageDigest.getInstance("SHA-256");
            return HexFormat.of().formatHex(digest.digest(value.getBytes(StandardCharsets.UTF_8)));
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException("SHA-256 not supported", e);
        }
    }

    private static final class TaskDocument {
        private final Long taskId;
        private final String sourceText;
        private final String textHash;

        private TaskDocument(Long taskId, String sourceText, String textHash) {
            this.taskId = taskId;
            this.sourceText = sourceText;
            this.textHash = textHash;
        }
    }

    private record RefreshPlan(List<Long> deletedTaskIds, List<TaskDocument> staleDocuments) {}
}
