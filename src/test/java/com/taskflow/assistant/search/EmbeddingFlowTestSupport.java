package com.taskflow.assistant.search;

import com.taskflow.assistant.search.generator.TaskSearchIntentParser;
import com.taskflow.calendarsync.outbox.CalendarOutboxRepository;
import com.taskflow.identity.security.JwtTokenProvider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import com.taskflow.planning.project.ProjectRepository;
import com.taskflow.planning.task.TaskHistoryRepository;
import com.taskflow.planning.task.TaskRepository;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.UUID;
import org.junit.jupiter.api.AfterEach;
import org.springframework.ai.embedding.Embedding;
import org.springframework.ai.embedding.EmbeddingModel;
import org.springframework.ai.embedding.EmbeddingRequest;
import org.springframework.ai.embedding.EmbeddingResponse;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.webmvc.test.autoconfigure.AutoConfigureMockMvc;
import org.springframework.test.context.bean.override.mockito.MockitoBean;
import org.springframework.test.web.servlet.MockMvc;
import org.springframework.transaction.PlatformTransactionManager;
import org.springframework.transaction.support.TransactionTemplate;

@SpringBootTest(
        properties = {
            "outbox.worker.enabled=false",
            "gemini.search.semantic-enabled=true",
            "gemini.search.api-key=test-key",
            "gemini.search.schema-management-enabled=true"
        })
@AutoConfigureMockMvc
abstract class EmbeddingFlowTestSupport {

    @Autowired
    protected MockMvc mvc;

    @Autowired
    protected GeminiSearchProperties properties;

    @Autowired
    protected UserRepository userRepository;

    @Autowired
    protected ProjectRepository projectRepository;

    @Autowired
    protected TaskRepository taskRepository;

    @Autowired
    protected JwtTokenProvider jwtTokenProvider;

    @Autowired
    private TaskHistoryRepository historyRepository;

    @Autowired
    private CalendarOutboxRepository outboxRepository;

    @Autowired
    private PlatformTransactionManager transactionManager;

    @MockitoBean
    protected EmbeddingModel embeddingModel;

    @MockitoBean
    protected TaskSearchIntentParser taskSearchIntentParser;

    protected User user;

    protected User saveUser(String prefix) {
        user = userRepository.saveAndFlush(
                User.createGoogleUser(prefix + "-" + UUID.randomUUID() + "@example.test", prefix));
        return user;
    }

    protected String token() {
        return jwtTokenProvider.generateToken(user.getId(), user.getSessionVersion());
    }

    protected EmbeddingResponse vectorsFor(EmbeddingRequest request) {
        List<Embedding> embeddings = new ArrayList<>();
        for (int index = 0; index < request.getInstructions().size(); index++) {
            float[] values = new float[properties.getEmbeddingDimensions()];
            Arrays.fill(values, 0.01f);
            embeddings.add(new Embedding(values, index));
        }
        return new EmbeddingResponse(embeddings);
    }

    @AfterEach
    void cleanUpOwnedRows() {
        if (user == null) {
            return;
        }
        new TransactionTemplate(transactionManager).executeWithoutResult(ignored -> {
            outboxRepository.deleteOwnedBy(user.getId());
            historyRepository.deleteOwnedBy(user.getId());
            taskRepository.deleteOwnedBy(user.getId());
            projectRepository.deleteOwnedBy(user.getId());
            userRepository.deleteById(user.getId());
        });
    }
}
