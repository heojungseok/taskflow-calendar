package com.taskflow.identity.web;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.eq;
import static org.mockito.BDDMockito.given;
import static org.mockito.BDDMockito.willThrow;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.verify;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.get;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.cookie;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.jsonPath;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

import com.taskflow.common.ErrorCode;
import com.taskflow.common.exception.BusinessException;
import com.taskflow.identity.auth.AuthService;
import com.taskflow.identity.security.AuthSession;
import com.taskflow.identity.security.JwtAuthenticationFilter;
import com.taskflow.identity.security.JwtTokenProvider;
import com.taskflow.identity.security.SecurityConfig;
import com.taskflow.identity.user.Provider;
import com.taskflow.identity.user.User;
import com.taskflow.identity.user.UserRepository;
import jakarta.servlet.http.Cookie;
import java.time.Instant;
import java.util.List;
import java.util.Optional;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.webmvc.test.autoconfigure.WebMvcTest;
import org.springframework.context.annotation.Import;
import org.springframework.security.web.SecurityFilterChain;
import org.springframework.security.web.access.intercept.AuthorizationFilter;
import org.springframework.security.web.session.SessionManagementFilter;
import org.springframework.test.context.bean.override.mockito.MockitoBean;
import org.springframework.test.web.servlet.MockMvc;
import org.springframework.test.web.servlet.MvcResult;
import org.springframework.test.web.servlet.request.MockHttpServletRequestBuilder;

@WebMvcTest(AuthController.class)
@Import({SecurityConfig.class, SessionCookieService.class})
class AuthControllerSecurityTest {

    private static final String TOKEN = "session-token";

    @Autowired
    MockMvc mvc;

    @Autowired
    SecurityFilterChain securityFilterChain;

    @MockitoBean
    AuthService authService;

    @MockitoBean
    JwtTokenProvider jwtTokenProvider;

    @MockitoBean
    UserRepository userRepository;

    @Test
    void sessionEndpointBootstrapsCsrfForAnonymousBrowser() throws Exception {
        mvc.perform(get("/api/auth/session"))
                .andExpect(status().isOk())
                .andExpect(cookie().exists("XSRF-TOKEN"))
                .andExpect(cookie().secure("XSRF-TOKEN", true))
                .andExpect(jsonPath("$.data.authenticated").value(false));
        verify(jwtTokenProvider, never()).getExpiration(any());
    }

    @Test
    void authenticatedSessionUsesJwtExpiration() throws Exception {
        Instant expiresAt = Instant.parse("2026-08-25T03:00:00Z");
        stubAuthenticatedUser();
        given(jwtTokenProvider.getExpiration(TOKEN)).willReturn(expiresAt);
        given(authService.findUserType(7L)).willReturn(Optional.of(Provider.GOOGLE));

        mvc.perform(get("/api/auth/session").cookie(new Cookie("TASKFLOW_SESSION", TOKEN)))
                .andExpect(status().isOk())
                .andExpect(jsonPath("$.data.authenticated").value(true))
                .andExpect(jsonPath("$.data.userType").value("GOOGLE"))
                .andExpect(jsonPath("$.data.expiresAt").value(expiresAt.toString()));

        verify(authService).findUserType(7L);
    }

    @Test
    void jwtAuthenticationRunsAfterSessionManagementAndBeforeAuthorization() {
        List<?> filters = securityFilterChain.getFilters();
        int jwt = filters.indexOf(filters.stream()
                .filter(JwtAuthenticationFilter.class::isInstance)
                .findFirst()
                .orElseThrow());
        int session = filters.indexOf(filters.stream()
                .filter(SessionManagementFilter.class::isInstance)
                .findFirst()
                .orElseThrow());
        int authorization = filters.indexOf(filters.stream()
                .filter(AuthorizationFilter.class::isInstance)
                .findFirst()
                .orElseThrow());

        assertThat(jwt).isGreaterThan(session).isLessThan(authorization);
    }

    @Test
    void demoSessionRequiresCsrfAndSetsHttpOnlyCookie() throws Exception {
        Instant expiresAt = Instant.now().plusSeconds(300);
        given(authService.createDemoSession("127.0.0.1"))
                .willReturn(new AuthSession(TOKEN, 7L, Provider.DEMO, expiresAt));

        mvc.perform(post("/api/auth/demo")).andExpect(status().isForbidden());

        mvc.perform(withCsrf(post("/api/auth/demo")))
                .andExpect(status().isOk())
                .andExpect(cookie().httpOnly("TASKFLOW_SESSION", true))
                .andExpect(cookie().secure("TASKFLOW_SESSION", true))
                .andExpect(cookie().value("TASKFLOW_SESSION", TOKEN))
                .andExpect(jsonPath("$.data.authenticated").value(true))
                .andExpect(jsonPath("$.data.userType").value("DEMO"));
    }

    @Test
    @DisplayName("DEMO 수용 한도를 넘으면 503과 DEMO_CAPACITY_REACHED를 돌려주고 세션 쿠키를 주지 않는다")
    void demoSessionAtCapacityReturnsServiceUnavailable() throws Exception {
        given(authService.createDemoSession(any())).willThrow(new BusinessException(ErrorCode.DEMO_CAPACITY_REACHED));

        mvc.perform(withCsrf(post("/api/auth/demo")))
                .andExpect(status().isServiceUnavailable())
                .andExpect(jsonPath("$.error.code").value("DEMO_CAPACITY_REACHED"))
                .andExpect(cookie().doesNotExist("TASKFLOW_SESSION"));
    }

    @Test
    @DisplayName("nginx가 넘긴 X-Real-IP를 DEMO 생성의 IP로 쓴다")
    void demoSessionUsesClientIpForwardedByNginx() throws Exception {
        given(authService.createDemoSession("203.0.113.7"))
                .willReturn(
                        new AuthSession(TOKEN, 7L, Provider.DEMO, Instant.now().plusSeconds(300)));

        mvc.perform(withCsrf(post("/api/auth/demo")).header("X-Real-IP", "203.0.113.7"))
                .andExpect(status().isOk());
    }

    @Test
    @DisplayName("같은 IP의 DEMO 한도를 넘으면 429와 DEMO_IP_LIMIT를 돌려주고 세션 쿠키를 주지 않는다")
    void demoSessionOverIpLimitReturnsTooManyRequests() throws Exception {
        given(authService.createDemoSession(any())).willThrow(new BusinessException(ErrorCode.DEMO_IP_LIMIT));

        mvc.perform(withCsrf(post("/api/auth/demo")).header("X-Real-IP", "203.0.113.7"))
                .andExpect(status().isTooManyRequests())
                .andExpect(jsonPath("$.error.code").value("DEMO_IP_LIMIT"))
                .andExpect(cookie().doesNotExist("TASKFLOW_SESSION"));
    }

    @Test
    void managementHealthAndPrometheusAllowAnonymousScraping() throws Exception {
        mvc.perform(get("/actuator/health/readiness")).andExpect(status().isNotFound());
        mvc.perform(get("/actuator/prometheus")).andExpect(status().isNotFound());
    }

    @Test
    void logoutRequiresCsrfAndClearsSessionCookie() throws Exception {
        stubAuthenticatedUser();

        mvc.perform(post("/api/auth/logout").cookie(new Cookie("TASKFLOW_SESSION", TOKEN)))
                .andExpect(status().isForbidden());
        verify(authService, never()).logout(any());

        MockHttpServletRequestBuilder logout = withCsrf(post("/api/auth/logout"));
        mvc.perform(logout.cookie(new Cookie("TASKFLOW_SESSION", TOKEN)))
                .andExpect(status().isOk())
                .andExpect(cookie().maxAge("TASKFLOW_SESSION", 0));
        verify(authService).logout(7L);
    }

    @Test
    void logoutFailureStillClearsCookieAndReturnsServerError() throws Exception {
        stubAuthenticatedUser();
        willThrow(new IllegalStateException("Authenticated user not found"))
                .given(authService)
                .logout(7L);

        MockHttpServletRequestBuilder logout = withCsrf(post("/api/auth/logout"));
        mvc.perform(logout.cookie(new Cookie("TASKFLOW_SESSION", TOKEN)))
                .andExpect(status().isInternalServerError())
                .andExpect(cookie().maxAge("TASKFLOW_SESSION", 0));
    }

    private void stubAuthenticatedUser() {
        User user = mock(User.class);
        given(jwtTokenProvider.validateToken(TOKEN)).willReturn(true);
        given(jwtTokenProvider.getUserIdFromToken(TOKEN)).willReturn(7L);
        given(jwtTokenProvider.getSessionVersion(TOKEN)).willReturn(3);
        given(userRepository.findById(7L)).willReturn(Optional.of(user));
        given(user.isSessionActive(eq(3), any(Instant.class))).willReturn(true);
    }

    private MockHttpServletRequestBuilder withCsrf(MockHttpServletRequestBuilder request) throws Exception {
        MvcResult bootstrap = mvc.perform(get("/api/auth/session")).andReturn();
        Cookie csrf = bootstrap.getResponse().getCookie("XSRF-TOKEN");
        return request.cookie(csrf).header("X-XSRF-TOKEN", csrf.getValue());
    }
}
