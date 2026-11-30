package com.taskflow.identity.oauth;

import static com.taskflow.identity.oauth.OAuthStateSigner.OAuthAttempt.CONSENT_RETRY;
import static com.taskflow.identity.oauth.OAuthStateSigner.OAuthAttempt.NORMAL;
import static org.assertj.core.api.Assertions.assertThat;

import java.time.Clock;
import java.time.Duration;
import java.time.Instant;
import java.time.ZoneId;
import java.time.ZoneOffset;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

class OAuthStateSignerTest {

    private static final Instant NOW = Instant.parse("2026-08-19T12:00:00Z");
    private static final String SECRET = "test-secret-test-secret-test-secret-test-secret";

    private final MutableClock clock = new MutableClock(NOW);
    private final OAuthStateSigner signer = new OAuthStateSigner(clock, Duration.ofMinutes(10), SECRET);

    @Test
    @DisplayName("발급한 state는 서버가 정한 OAuth 시도 종류로 검증된다")
    void issuedStateCarriesTheServerAuthorizedAttempt() {
        String normal = signer.generateState(NORMAL);
        String retry = signer.generateState(CONSENT_RETRY);

        assertThat(signer.verifyState(normal)).contains(NORMAL);
        assertThat(signer.verifyState(retry)).contains(CONSENT_RETRY);
    }

    @Test
    @DisplayName("state의 어느 부분이든 바꾸면 거절한다")
    void tamperedStateIsRejected() {
        String state = signer.generateState(NORMAL);
        String forgedAttempt = state.replace(".NORMAL.", ".CONSENT_RETRY.");
        String flipped = state.substring(0, state.length() - 1) + (state.endsWith("A") ? "B" : "A");

        assertThat(signer.verifyState(forgedAttempt)).isEmpty();
        assertThat(signer.verifyState(flipped)).isEmpty();
        assertThat(signer.verifyState("not-a-state")).isEmpty();
        assertThat(signer.verifyState(null)).isEmpty();
    }

    @Test
    @DisplayName("다른 비밀로 서명한 state는 거절한다")
    void stateSignedWithAnotherSecretIsRejected() {
        String foreign = new OAuthStateSigner(clock, Duration.ofMinutes(10), SECRET + "x").generateState(NORMAL);

        assertThat(signer.verifyState(foreign)).isEmpty();
    }

    @Test
    @DisplayName("발급 뒤 10분이 지나면 거절한다")
    void stateExpiresAfterTenMinutes() {
        String state = signer.generateState(CONSENT_RETRY);
        clock.instant = NOW.plus(Duration.ofMinutes(10));

        assertThat(signer.verifyState(state)).isEmpty();
    }

    @Test
    @DisplayName("서버에 저장하지 않으므로 발급을 반복해도 막히지 않는다")
    void issuingManyStatesNeverFails() {
        for (int i = 0; i < 5_000; i++) {
            signer.generateState(NORMAL);
        }

        assertThat(signer.verifyState(signer.generateState(NORMAL))).contains(NORMAL);
    }

    private static final class MutableClock extends Clock {
        private Instant instant;

        private MutableClock(Instant instant) {
            this.instant = instant;
        }

        @Override
        public ZoneId getZone() {
            return ZoneOffset.UTC;
        }

        @Override
        public Clock withZone(ZoneId zone) {
            return this;
        }

        @Override
        public Instant instant() {
            return instant;
        }
    }
}
