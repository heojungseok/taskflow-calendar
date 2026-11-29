package com.taskflow.assistant.search;

import java.util.List;

public record SemanticQuery(List<Double> vector, SemanticSearchStatus status) {}
