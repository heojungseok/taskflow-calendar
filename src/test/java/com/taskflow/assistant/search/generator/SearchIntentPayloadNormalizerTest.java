package com.taskflow.assistant.search.generator;

import static org.assertj.core.api.Assertions.assertThat;

import com.taskflow.assistant.search.SearchActionIntent;
import com.taskflow.assistant.search.SearchIntent;
import com.taskflow.assistant.search.SearchPriorityIntent;
import com.taskflow.assistant.search.SearchTargetType;
import com.taskflow.assistant.search.SearchTimeIntent;
import com.taskflow.planning.task.TaskStatus;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Nested;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.CsvSource;
import tools.jackson.databind.json.JsonMapper;

class SearchIntentPayloadNormalizerTest {

    @Test
    @DisplayName("모델이 문자열 칸에 객체·배열을 넣어도 기본값으로 정규화한다")
    void nonTextValuesFallBackToDefaults() {
        SearchIntent intent = normalize("배포", """
                {"target":{"x":1},"domain":["WORK"],"action":{},"time":[],\
                "priority":{},"sync":[1],"extra":[{}],"status":[[]]}""");

        assertThat(intent.getTargetType()).isEqualTo(SearchTargetType.MIXED);
    }

    @Test
    @DisplayName("짧은 키로 온 응답을 검색 의도 필드로 읽는다")
    void readsShortKeys() {
        SearchIntent intent = normalize("이번 주 막힌 견적서 보내기", """
                {"target":"task","action":"submit","topics":["견적서"],"time":"this_week",\
                "status":["BLOCKED"],"conf":0.8}""");

        assertThat(intent.getTargetType()).isEqualTo(SearchTargetType.TASK);
        assertThat(intent.getMainAction()).isEqualTo(SearchActionIntent.SUBMIT);
        assertThat(intent.getTopicTerms()).containsExactly("견적서");
        assertThat(intent.getTimeIntent()).isEqualTo(SearchTimeIntent.THIS_WEEK);
        assertThat(intent.getStatusIntents()).containsExactly(TaskStatus.BLOCKED);
        assertThat(intent.getOverallConfidence()).isEqualTo(0.8d);
    }

    @Nested
    @DisplayName("질의에 근거가 없는 값은 버린다")
    class EvidenceGuard {

        @ParameterizedTest(name = "{0} → {2}")
        @CsvSource({
            "오늘 마감인 세금 납부, REQUESTED, ''",
            "아직 시작 안 한 견적, REQUESTED, REQUESTED",
            "깔끔하게 털어낸 세무 자료, DONE, DONE",
            "업체가 연락이 없어 못 나가는 시공, BLOCKED, BLOCKED",
            "아직 시작안한 견적, REQUESTED, REQUESTED",
            "시작 전인 디자인 작업, REQUESTED, REQUESTED",
            "미착수 과제, REQUESTED, REQUESTED",
            "견적 요청 메일 보내기, REQUESTED, ''"
        })
        @DisplayName("요청됨 상태만 질의의 시작 전 단서를 요구하고 다른 상태는 모델 판단을 둔다")
        void requestedStatusNeedsCue(String query, String status, String expected) {
            SearchIntent intent = normalize(query, "{\"target\":\"task\",\"status\":[\"" + status + "\"]}");

            assertThat(intent.getStatusIntents().stream().map(Enum::name).toList())
                    .isEqualTo(expected.isEmpty() ? java.util.List.of() : java.util.List.of(expected));
        }

        @ParameterizedTest(name = "{0} → {2}")
        @CsvSource({
            "이번 주까지 제출해야 하는 서류, must_do, NONE",
            "오늘 마감인 일, urgent, NONE",
            "꼭 해야 하는 계약서 검토, must_do, MUST_DO",
            "급한 배포 작업, urgent, URGENT",
            "중요한 발표 자료, important, IMPORTANT",
            "나중에 해도 되는 책상 정리, deferred, DEFERRED",
            "급해 보이는 일, urgent, URGENT",
            "여유있을 때 할 일, deferred, DEFERRED",
            "급하지 않은 정리, deferred, DEFERRED"
        })
        @DisplayName("우선순위는 질의에 명시 단어가 있을 때만 남긴다")
        void priorityNeedsExplicitWord(String query, String priority, SearchPriorityIntent expected) {
            SearchIntent intent = normalize(query, "{\"target\":\"task\",\"priority\":\"" + priority + "\"}");

            assertThat(intent.getPriorityIntent()).isEqualTo(expected);
        }

        @Test
        @DisplayName("장소어·사람은 질의에 쓰인 낱말만 남긴다")
        void placesAndPeopleMustAppearInQuery() {
            SearchIntent invented = normalize("부모님 선물 사기", """
                    {"target":"task","places":["선물 구매 장소"],"people":["부모님","친구"]}""");
            SearchIntent grounded = normalize("동생이랑 우체국 가서 택배 부치기", """
                    {"target":"task","places":["우체국"],"people":["동생"]}""");

            assertThat(invented.getLocationTerms()).isEmpty();
            assertThat(invented.getParticipantTerms()).containsExactly("부모님");
            assertThat(grounded.getLocationTerms()).containsExactly("우체국");
            assertThat(grounded.getParticipantTerms()).containsExactly("동생");
        }

        @Test
        @DisplayName("질의에 있어도 '누군가와' 같은 일반 동행 표현은 사람으로 두지 않는다")
        void genericCompanionWordsAreNotPeople() {
            SearchIntent intent = normalize("누군가와 병원 가기", """
                    {"target":"task","people":["누군가와"],"places":["병원"]}""");

            assertThat(intent.getParticipantTerms()).isEmpty();
        }

        @Test
        @DisplayName("근거 없는 낱말을 먼저 지운 뒤 개수를 자른다")
        void groundsBeforeLimiting() {
            SearchIntent intent = normalize("치과 예약", """
                    {"target":"task","places":["가","나","다","라","치과"]}""");

            assertThat(intent.getLocationTerms()).containsExactly("치과");
        }

        @Test
        @DisplayName("모델이 동행 조건을 보내도 쓰지 않는다")
        void ignoresCompanionFromModel() {
            SearchIntent intent = normalize(
                    "에어컨 수리 맡기기", "{\"target\":\"task\",\"genericCompanionRequired\":true,\"companion\":true}");

            assertThat(intent.isGenericCompanionRequired()).isFalse();
        }
    }

    private static SearchIntent normalize(String query, String payload) {
        return SearchIntentPayloadNormalizer.normalize(
                query, JsonMapper.builder().build().readTree(payload));
    }
}
