package com.taskflow.assistant.search;

import java.util.List;

public record TaskEmbeddingRefreshRequested(List<Long> taskIds) {}
