package com.taskflow.assistant.search.generator;

import com.taskflow.assistant.llm.LlmFeature;
import com.taskflow.assistant.llm.LlmRequest;
import com.taskflow.assistant.search.*;
import com.taskflow.assistant.search.GeminiSearchProperties;
import java.util.*;

/** 검색 의도 파싱용 LLM 요청: 시스템 지시, 예시가 담긴 사용자 프롬프트, 응답 스키마. */
final class SearchIntentRequest {

    private SearchIntentRequest() {}

    static LlmRequest build(GeminiSearchProperties properties, String query) {
        return new LlmRequest(
                LlmFeature.SEARCH_INTENT,
                systemInstruction(),
                userPrompt(query),
                responseJsonSchema(),
                properties.getTemperature(),
                null,
                null);
    }

    private static String systemInstruction() {
        return """
               당신은 자연어 Task 검색 질의를 구조화하는 intent parsing 보조자다.
               응답은 반드시 JSON 스키마를 따라라.
               JSON은 공백과 줄바꿈 없이 한 줄로 써라.
               허용된 enum 값만 사용하라.
               검색 결과 설명을 쓰지 말고 질의를 해석한 구조만 반환하라.
               kind와 relation은 서버가 다시 정규화하는 참고 힌트일 뿐이므로, 언어적으로만 보수적으로 판단하라.
               '누군가', '누구', '아무개' 같은 일반 표현은 people에 넣지 마라.
               사람/장소/행동 조건이 함께 드러나는 복합 질의만 RELATIONAL_SEARCH로 두고, 애매하면 TOPIC_SEARCH를 우선하라.
               막연한 탐색 질의만 BROAD_SEARCH다.
               relation은 같은 일정 안에서 조건이 함께 성립해야 함이 분명할 때만 PREFER_ALL로 두고, 그 외에는 ALLOW_PARTIAL로 둬라.
               아래 필드는 질의에 해당 표현이 있을 때만 값을 정하고, 없으면 기본값을 둬라.
               time(기본 unspecified): today=오늘, this_week=이번 주(까지·안에 포함), this_month=이번 달(말까지 포함), upcoming=곧·다가오는·앞으로, recent=최근·요즘, overdue=마감·기한이 이미 지난 것이나 이미 했어야 하는 것('오늘 마감'처럼 마감일만 말하면 그 시간 값), deferred=미루거나 보류한 것. '이번 주'는 upcoming이 아니라 this_week다.
               status(기본 []): REQUESTED=아직 시작 안 한·요청된, IN_PROGRESS=진행 중·하고 있는, BLOCKED=막힌·못 하고 있는, DONE=완료한·끝난. 상태 표현이 있으면 반드시 넣어라.
               priority(기본 none): urgent=급한, important=중요한, must_do=꼭·반드시, deferred=나중에 해도 되는. '~해야 하는'만으로는 none이다.
               target(기본 task): 질의가 프로젝트 자체를 찾으면 project, '일정·할 일·작업·건'처럼 Task를 가리키면 task, 무엇을 찾는지 전혀 말하지 않으면 mixed.
               action(기본 unknown): 행동을 뜻하는 동사나 동작 명사('~하다'를 붙일 수 있는 명사)가 enum 행동에 해당할 때만 고르고, 대상 명사만 있거나 enum에 없는 행동이면 unknown.\
               """;
    }

    private static String userPrompt(String query) {
        return "아래 자연어 검색 질의를 Task 검색 intent로 구조화하라.\n"
                + "topics는 '일정', '작업', '업무', '할 일' 같은 범용어를 제외한 핵심 주제어만 0~5개로 줄여라.\n"
                + "action은 질의의 중심 행동 하나만 선택하라.\n"
                + "extra는 부가 행동만 넣어라.\n"
                + "people에는 사람·주체 조건을 넣어라.\n"
                + "places에는 장소·기관·방문 대상을 넣어라.\n"
                + "kind와 relation은 검색 정책이 아니라 언어 해석 힌트로만 판단하라.\n"
                + "예시 1\n"
                + "query: 화상 회의 일정들\n"
                + "{\"kind\":\"TOPIC_SEARCH\",\"target\":\"task\",\"domain\":\"work\",\"action\":\"meet\",\"extra\":[],\"topics\":[\"화상 회의\"],\"people\":[],\"places\":[],\"time\":\"unspecified\",\"priority\":\"none\",\"status\":[],\"sync\":\"any\",\"relation\":\"ALLOW_PARTIAL\",\"conf\":0.9}\n"
                + "예시 2\n"
                + "query: 친구 만나서 병원 가는 거\n"
                + "{\"kind\":\"RELATIONAL_SEARCH\",\"target\":\"task\",\"domain\":\"personal\",\"action\":\"visit\",\"extra\":[\"meet\"],\"topics\":[],\"people\":[\"친구\"],\"places\":[\"병원\"],\"time\":\"unspecified\",\"priority\":\"none\",\"status\":[],\"sync\":\"any\",\"relation\":\"PREFER_ALL\",\"conf\":0.92}\n"
                + "예시 3\n"
                + "query: 누군가와 병원 가기\n"
                + "{\"kind\":\"RELATIONAL_SEARCH\",\"target\":\"task\",\"domain\":\"life\",\"action\":\"visit\",\"extra\":[],\"topics\":[],\"people\":[],\"places\":[\"병원\"],\"time\":\"unspecified\",\"priority\":\"none\",\"status\":[],\"sync\":\"any\",\"relation\":\"PREFER_ALL\",\"conf\":0.86}\n"
                + "예시 4\n"
                + "query: 중요한 일정\n"
                + "{\"kind\":\"BROAD_SEARCH\",\"target\":\"task\",\"domain\":\"unknown\",\"action\":\"unknown\",\"extra\":[],\"topics\":[],\"people\":[],\"places\":[],\"time\":\"unspecified\",\"priority\":\"important\",\"status\":[],\"sync\":\"any\",\"relation\":\"ALLOW_PARTIAL\",\"conf\":0.45}\n"
                + "예시 5\n"
                + "query: 어제 끝냈어야 했는데 막힌 견적서\n"
                + "{\"kind\":\"TOPIC_SEARCH\",\"target\":\"task\",\"domain\":\"work\",\"action\":\"unknown\",\"extra\":[],\"topics\":[\"견적서\"],\"people\":[],\"places\":[],\"time\":\"overdue\",\"priority\":\"none\",\"status\":[\"BLOCKED\"],\"sync\":\"any\",\"relation\":\"ALLOW_PARTIAL\",\"conf\":0.85}\n"
                + "예시 6\n"
                + "query: 앱 리뉴얼 관련 프로젝트\n"
                + "{\"kind\":\"TOPIC_SEARCH\",\"target\":\"project\",\"domain\":\"work\",\"action\":\"unknown\",\"extra\":[],\"topics\":[\"앱\",\"리뉴얼\"],\"people\":[],\"places\":[],\"time\":\"unspecified\",\"priority\":\"none\",\"status\":[],\"sync\":\"any\",\"relation\":\"ALLOW_PARTIAL\",\"conf\":0.85}\n"
                + "query: " + query;
    }

    private static Map<String, Object> responseJsonSchema() {
        Map<String, Object> stringField = Map.of("type", "string");
        Map<String, Object> numberField = Map.of("type", "number");

        Map<String, Object> enumField = new LinkedHashMap<>();
        enumField.put("type", "string");

        Map<String, Object> targetTypeField = new LinkedHashMap<>(enumField);
        targetTypeField.put("enum", List.of("task", "project", "mixed"));

        Map<String, Object> queryTypeField = new LinkedHashMap<>(enumField);
        queryTypeField.put("enum", List.of("TOPIC_SEARCH", "RELATIONAL_SEARCH", "BROAD_SEARCH"));

        Map<String, Object> domainTypeField = new LinkedHashMap<>(enumField);
        domainTypeField.put("enum", List.of("work", "personal", "life", "mixed", "unknown"));

        Map<String, Object> actionItemField = new LinkedHashMap<>(enumField);
        actionItemField.put(
                "enum", List.of("prepare", "submit", "buy", "visit", "meet", "organize", "fix", "check", "unknown"));

        Map<String, Object> timeIntentField = new LinkedHashMap<>(enumField);
        timeIntentField.put(
                "enum",
                List.of(
                        "today",
                        "this_week",
                        "this_month",
                        "upcoming",
                        "recent",
                        "overdue",
                        "deferred",
                        "unspecified"));

        Map<String, Object> priorityIntentField = new LinkedHashMap<>(enumField);
        priorityIntentField.put("enum", List.of("urgent", "important", "must_do", "deferred", "none"));

        Map<String, Object> statusItemField = new LinkedHashMap<>(enumField);
        statusItemField.put("enum", List.of("REQUESTED", "IN_PROGRESS", "BLOCKED", "DONE"));

        Map<String, Object> syncIntentField = new LinkedHashMap<>(enumField);
        syncIntentField.put("enum", List.of("synced", "unsynced", "failed", "any"));

        Map<String, Object> actionArray = new LinkedHashMap<>();
        actionArray.put("type", "array");
        actionArray.put("items", actionItemField);

        Map<String, Object> stringArray = new LinkedHashMap<>();
        stringArray.put("type", "array");
        stringArray.put("items", stringField);

        Map<String, Object> statusArray = new LinkedHashMap<>();
        statusArray.put("type", "array");
        statusArray.put("items", statusItemField);

        Map<String, Object> relationPolicyField = new LinkedHashMap<>(enumField);
        relationPolicyField.put("enum", List.of("PREFER_ALL", "ALLOW_PARTIAL"));

        Map<String, Object> properties = new LinkedHashMap<>();
        properties.put("kind", queryTypeField);
        properties.put("target", targetTypeField);
        properties.put("domain", domainTypeField);
        properties.put("action", actionItemField);
        properties.put("extra", actionArray);
        properties.put("topics", stringArray);
        properties.put("people", stringArray);
        properties.put("places", stringArray);
        properties.put("time", timeIntentField);
        properties.put("priority", priorityIntentField);
        properties.put("status", statusArray);
        properties.put("sync", syncIntentField);
        properties.put("relation", relationPolicyField);
        properties.put("conf", numberField);

        Map<String, Object> schema = new LinkedHashMap<>();
        schema.put("type", "object");
        schema.put("properties", properties);
        schema.put(
                "required",
                List.of(
                        "target",
                        "kind",
                        "domain",
                        "action",
                        "extra",
                        "topics",
                        "people",
                        "places",
                        "time",
                        "priority",
                        "status",
                        "sync",
                        "relation",
                        "conf"));
        schema.put("additionalProperties", false);
        return schema;
    }
}
