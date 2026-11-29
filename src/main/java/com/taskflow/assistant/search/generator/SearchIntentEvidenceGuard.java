package com.taskflow.assistant.search.generator;

import com.taskflow.assistant.search.SearchPriorityIntent;
import com.taskflow.planning.task.TaskStatus;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import org.springframework.util.StringUtils;

final class SearchIntentEvidenceGuard {

    private static final List<String> REQUESTED_CUES =
            List.of("시작안", "시작도안", "시작전", "시작하지", "안한", "착수전", "미착수", "손도안", "손안댄", "요청된", "요청받");
    private static final Map<SearchPriorityIntent, List<String>> PRIORITY_CUES = Map.of(
            SearchPriorityIntent.MUST_DO, List.of("꼭", "반드시", "무조건", "필수"),
            SearchPriorityIntent.URGENT, List.of("급한", "급하게", "급히", "급해", "긴급", "당장", "시급"),
            SearchPriorityIntent.IMPORTANT, List.of("중요"),
            SearchPriorityIntent.DEFERRED, List.of("나중", "미뤄도", "미룬", "천천히", "여유", "급하지않"));
    private static final List<String> GENERIC_PEOPLE = List.of("누군가", "누구", "아무개", "아무나");

    private SearchIntentEvidenceGuard() {}

    static List<TaskStatus> statuses(String query, List<TaskStatus> statuses) {
        List<TaskStatus> kept = new ArrayList<>();
        for (TaskStatus status : statuses) {
            if (status != TaskStatus.REQUESTED || containsAny(query, REQUESTED_CUES)) {
                kept.add(status);
            }
        }
        return kept;
    }

    static SearchPriorityIntent priority(String query, SearchPriorityIntent priority) {
        List<String> cues = PRIORITY_CUES.get(priority);
        if (cues == null || containsAny(query, cues)) {
            return priority;
        }
        return SearchPriorityIntent.NONE;
    }

    static List<String> groundedTerms(String query, List<String> terms) {
        String squeezed = squeeze(query);
        List<String> kept = new ArrayList<>();
        for (String term : terms) {
            if (squeezed.contains(squeeze(term))) {
                kept.add(term);
            }
        }
        return kept;
    }

    static List<String> groundedPeople(String query, List<String> terms) {
        List<String> kept = new ArrayList<>();
        for (String term : groundedTerms(query, terms)) {
            if (!containsAny(term, GENERIC_PEOPLE)) {
                kept.add(term);
            }
        }
        return kept;
    }

    private static boolean containsAny(String text, List<String> cues) {
        String squeezed = squeeze(text);
        for (String cue : cues) {
            if (squeezed.contains(cue)) {
                return true;
            }
        }
        return false;
    }

    private static String squeeze(String value) {
        return StringUtils.trimAllWhitespace(value == null ? "" : value).toLowerCase(Locale.ROOT);
    }
}
