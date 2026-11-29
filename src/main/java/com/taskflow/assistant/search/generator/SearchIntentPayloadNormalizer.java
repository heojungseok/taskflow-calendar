package com.taskflow.assistant.search.generator;

import com.taskflow.assistant.search.*;
import com.taskflow.planning.task.TaskStatus;
import java.util.*;
import tools.jackson.databind.JsonNode;

/** 모델이 돌려준 검색 의도 JSON을 허용 값·개수·신뢰도 범위 안으로 정규화한다. */
final class SearchIntentPayloadNormalizer {

    private static final int MAX_TOPIC_TERMS = 5;
    private static final int MAX_PARTICIPANT_TERMS = 4;
    private static final int MAX_LOCATION_TERMS = 4;
    private static final Set<String> TOPIC_STOPWORDS = Set.of("일정", "작업", "업무", "할일", "할 일", "것");
    private static final Set<String> LEISURE_TERMS = Set.of("놀기", "놀이", "놀", "나들이", "여가", "데이트");

    private SearchIntentPayloadNormalizer() {}

    static SearchIntent normalize(String rawQuery, JsonNode payload) {
        SearchQueryType queryType =
                SearchQueryType.fromValue(payload.path("kind").asString("TOPIC_SEARCH"));
        SearchTargetType targetType = SearchTargetType.fromValue(text(payload, "target"));
        SearchDomainType domainType = SearchDomainType.fromValue(text(payload, "domain"));
        SearchActionIntent mainAction = SearchActionIntent.fromValue(text(payload, "action"));
        List<SearchActionIntent> secondaryActions = normalizeActionIntents(payload.path("extra"));
        List<String> topicTerms = normalizeTopicTerms(payload.path("topics"));
        List<String> participantTerms = people(rawQuery, payload);
        List<String> locationTerms = places(rawQuery, payload);
        SearchTimeIntent timeIntent = SearchTimeIntent.fromValue(text(payload, "time"));
        SearchPriorityIntent priorityIntent =
                SearchIntentEvidenceGuard.priority(rawQuery, SearchPriorityIntent.fromValue(text(payload, "priority")));
        List<TaskStatus> statusIntents =
                SearchIntentEvidenceGuard.statuses(rawQuery, normalizeStatusIntents(payload.path("status")));
        SearchSyncIntent syncIntent = SearchSyncIntent.fromValue(text(payload, "sync"));
        SearchRelationPolicy relationPolicy =
                SearchRelationPolicy.fromValue(payload.path("relation").asString("ALLOW_PARTIAL"));
        double overallConfidence = clampConfidence(payload.path("conf").asDouble(0.0d));
        Map<String, Double> fieldConfidence = new LinkedHashMap<>();

        if (mainAction == SearchActionIntent.UNKNOWN && containsLeisureTerm(topicTerms)) {
            mainAction = SearchActionIntent.MEET;
            fieldConfidence.putIfAbsent("mainAction", 0.72d);
            if (domainType == SearchDomainType.UNKNOWN) {
                domainType = SearchDomainType.PERSONAL;
                fieldConfidence.putIfAbsent("domainType", 0.68d);
            }
        }

        return SearchIntent.of(
                rawQuery,
                queryType,
                targetType,
                domainType,
                mainAction,
                secondaryActions,
                topicTerms,
                participantTerms,
                locationTerms,
                false,
                timeIntent,
                priorityIntent,
                statusIntents,
                syncIntent,
                relationPolicy,
                overallConfidence,
                fieldConfidence,
                List.of());
    }

    private static List<SearchActionIntent> normalizeActionIntents(JsonNode node) {
        Set<SearchActionIntent> intents = new LinkedHashSet<>();
        if (node.isArray()) {
            for (JsonNode item : node) {
                SearchActionIntent intent = SearchActionIntent.fromValue(item.asString(""));
                if (intent != SearchActionIntent.UNKNOWN) {
                    intents.add(intent);
                }
            }
        }
        return new ArrayList<>(intents);
    }

    private static String text(JsonNode payload, String key) {
        return payload.path(key).asString("");
    }

    private static List<String> people(String rawQuery, JsonNode payload) {
        List<String> grounded = SearchIntentEvidenceGuard.groundedPeople(rawQuery, allTerms(payload.path("people")));
        return limit(grounded, MAX_PARTICIPANT_TERMS);
    }

    private static List<String> places(String rawQuery, JsonNode payload) {
        List<String> grounded = SearchIntentEvidenceGuard.groundedTerms(rawQuery, allTerms(payload.path("places")));
        return limit(grounded, MAX_LOCATION_TERMS);
    }

    private static List<String> allTerms(JsonNode node) {
        return normalizeTerms(node, Integer.MAX_VALUE);
    }

    private static List<String> limit(List<String> terms, int maxSize) {
        return terms.size() <= maxSize ? terms : new ArrayList<>(terms.subList(0, maxSize));
    }

    private static List<String> normalizeTopicTerms(JsonNode node) {
        return normalizeTerms(node, MAX_TOPIC_TERMS);
    }

    private static List<String> normalizeTerms(JsonNode node, int maxSize) {
        Set<String> terms = new LinkedHashSet<>();
        if (node.isArray()) {
            for (JsonNode item : node) {
                String normalized = item.asString("").trim();
                if (!normalized.isBlank() && !isTopicStopword(normalized)) {
                    terms.add(normalized);
                }
                if (terms.size() >= maxSize) {
                    break;
                }
            }
        }
        return new ArrayList<>(terms);
    }

    private static boolean isTopicStopword(String value) {
        String normalized = value.toLowerCase(Locale.ROOT)
                .replaceAll("[^0-9a-zA-Z가-힣\\s]", " ")
                .replaceAll("\\s+", " ")
                .trim();
        return TOPIC_STOPWORDS.contains(normalized);
    }

    private static boolean containsLeisureTerm(List<String> topicTerms) {
        for (String topicTerm : topicTerms) {
            String normalized = topicTerm == null ? "" : topicTerm.trim().toLowerCase(Locale.ROOT);
            if (LEISURE_TERMS.contains(normalized)) {
                return true;
            }
        }
        return false;
    }

    private static List<TaskStatus> normalizeStatusIntents(JsonNode node) {
        List<TaskStatus> statuses = new ArrayList<>();
        if (!node.isArray()) {
            return statuses;
        }
        for (JsonNode item : node) {
            // 모델이 모르는 상태값을 주면 버린다
            String name = item.asString("").trim().toUpperCase(Locale.ROOT);
            Arrays.stream(TaskStatus.values())
                    .filter(status -> status.name().equals(name))
                    .findFirst()
                    .ifPresent(statuses::add);
        }
        return statuses;
    }

    private static double clampConfidence(double value) {
        if (Double.isNaN(value) || Double.isInfinite(value)) {
            return 0.0d;
        }
        return Math.max(0.0d, Math.min(1.0d, value));
    }
}
