package com.taskflow.identity.oauth;

import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.time.Clock;
import java.time.Duration;
import java.time.Instant;
import java.util.Base64;
import java.util.Optional;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.stereotype.Component;

/** 서버에 저장하지 않고 HMAC 서명으로 검증하는 OAuth state. 쿠키와 Google 왕복 값이 같은 문자열이다. */
@Component
public class OAuthStateStore {

    private static final int NONCE_BYTES = 32;
    private static final String HMAC = "HmacSHA256";
    private static final Base64.Encoder ENCODER = Base64.getUrlEncoder().withoutPadding();

    public enum OAuthAttempt {
        NORMAL("N"),
        CONSENT_RETRY("R");

        private final String code;

        OAuthAttempt(String code) {
            this.code = code;
        }

        private static Optional<OAuthAttempt> fromCode(String code) {
            for (OAuthAttempt attempt : values()) {
                if (attempt.code.equals(code)) {
                    return Optional.of(attempt);
                }
            }
            return Optional.empty();
        }
    }

    private final SecureRandom random = new SecureRandom();
    private final Clock clock;
    private final Duration ttl;
    private final byte[] key;

    @Autowired
    public OAuthStateStore(@Value("${jwt.secret}") String secret) {
        this(Clock.systemUTC(), Duration.ofMinutes(10), secret);
    }

    OAuthStateStore(Clock clock, Duration ttl, String secret) {
        this.clock = clock;
        this.ttl = ttl;
        this.key = hmac(secret.getBytes(StandardCharsets.UTF_8), "oauth-state");
    }

    public String generateState(OAuthAttempt attempt) {
        byte[] nonce = new byte[NONCE_BYTES];
        random.nextBytes(nonce);
        String payload = ENCODER.encodeToString(nonce) + "." + attempt.code + "."
                + clock.instant().getEpochSecond();
        return payload + "." + ENCODER.encodeToString(hmac(key, payload));
    }

    public Optional<OAuthAttempt> consumeState(String state) {
        if (state == null) {
            return Optional.empty();
        }
        String[] parts = state.split("\\.", -1);
        if (parts.length != 4) {
            return Optional.empty();
        }
        String payload = parts[0] + "." + parts[1] + "." + parts[2];
        byte[] expected = ENCODER.encode(hmac(key, payload));
        if (!MessageDigest.isEqual(expected, parts[3].getBytes(StandardCharsets.US_ASCII)) || expired(parts[2])) {
            return Optional.empty();
        }
        return OAuthAttempt.fromCode(parts[1]);
    }

    private boolean expired(String issuedAtSeconds) {
        try {
            Instant issuedAt = Instant.ofEpochSecond(Long.parseLong(issuedAtSeconds));
            return !issuedAt.plus(ttl).isAfter(clock.instant());
        } catch (NumberFormatException e) {
            return true;
        }
    }

    private static byte[] hmac(byte[] key, String message) {
        try {
            Mac mac = Mac.getInstance(HMAC);
            mac.init(new SecretKeySpec(key, HMAC));
            return mac.doFinal(message.getBytes(StandardCharsets.UTF_8));
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException("HMAC unavailable", e);
        }
    }
}
