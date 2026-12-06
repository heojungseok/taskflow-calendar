package com.taskflow.common;

import static org.assertj.core.api.Assertions.assertThat;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.get;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.jsonPath;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

import com.taskflow.common.exception.BusinessException;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.CsvSource;
import org.springframework.boot.test.system.CapturedOutput;
import org.springframework.boot.test.system.OutputCaptureExtension;
import org.springframework.http.MediaType;
import org.springframework.test.web.servlet.MockMvc;
import org.springframework.test.web.servlet.setup.MockMvcBuilders;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.RestController;

@ExtendWith(OutputCaptureExtension.class)
class GlobalExceptionHandlerTest {

    private MockMvc mvc;

    @BeforeEach
    void setUp() {
        mvc = MockMvcBuilders.standaloneSetup(new ProbeController())
                .setControllerAdvice(new GlobalExceptionHandler())
                .build();
    }

    @Test
    @DisplayName("깨진 JSON 본문은 500이 아니라 400 REQUEST_ERROR로 답하고, 본문을 남기지 않은 WARN 로그만 쓴다")
    void malformedJsonBody_isBadRequest(CapturedOutput output) throws Exception {
        mvc.perform(post("/probe").contentType(MediaType.APPLICATION_JSON).content("{\"title\":\"visitor-marker"))
                .andExpect(status().isBadRequest())
                .andExpect(jsonPath("$.error.code").value("REQUEST_ERROR"));

        assertThat(output.getOut())
                .contains("WARN")
                .contains("Unreadable request body")
                .doesNotContain("ERROR")
                .doesNotContain("visitor-marker");
    }

    @Test
    @DisplayName("enum으로 바꿀 수 없는 요청 파라미터는 400 REQUEST_ERROR로 답한다")
    void invalidEnumParam_isBadRequest() throws Exception {
        mvc.perform(get("/probe").param("color", "PURPLE"))
                .andExpect(status().isBadRequest())
                .andExpect(jsonPath("$.error.code").value("REQUEST_ERROR"));
    }

    @ParameterizedTest
    @CsvSource({
        "LLM_USER_LIMIT, 429",
        "LLM_BUSY, 503",
        "LLM_NOT_PERMITTED, 403",
        "RESOURCE_LIMIT, 409",
        "MUTATION_LIMIT, 429"
    })
    @DisplayName("사용 한도 오류 코드는 정해진 HTTP 상태로 답한다")
    void usageLimitCodesMapToStatus(ErrorCode code, int status) throws Exception {
        mvc.perform(get("/probe/limit").param("code", code.name()))
                .andExpect(status().is(status))
                .andExpect(jsonPath("$.error.code").value(code.getCode()));
    }

    enum Color {
        RED
    }

    record ProbeBody(String title) {}

    @RestController
    static class ProbeController {

        @PostMapping("/probe")
        ApiResponse<Void> create(@RequestBody ProbeBody body) {
            return ApiResponse.success(null);
        }

        @GetMapping("/probe")
        ApiResponse<Void> read(@RequestParam Color color) {
            return ApiResponse.success(null);
        }

        @GetMapping("/probe/limit")
        ApiResponse<Void> limit(@RequestParam ErrorCode code) {
            throw new BusinessException(code);
        }
    }
}
